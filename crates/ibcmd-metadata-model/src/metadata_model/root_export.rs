//! The export direction of the Configuration row: the stored row -> the
//! `<Configuration>` element of `Configuration.xml`, and the objects the row
//! lists -- what a name index built from rows needs first.
//!
//! The shared Configuration schema decodes the property tuple. The enclosing
//! sections, edition-dependent projections and derived fields are checked here.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_restructure::configuration_service::CompatibilityMode;

use super::{
    ConfigurationShape, FUNCTIONALITIES, SECTIONS, SHARE_REQUEST_TYPE_CLASS_ID, VERSION_8_1_PACKED,
    Wrapper, legacy_permissions_of, legacy_writer_permission_flags, legacy_writer_permissions_of,
    permission_flags, permission_table, permissions_of,
};
use crate::metadata_model::brace::{Brace, NIL_UUID, parse_row, serialize, serialize_row};
use crate::metadata_model::export::values::{Header, header, localized_element};
use crate::metadata_model::export::{
    Build, ExportContext, ObjectNames, atom, el, item, leaf, list, number, short, string, xml_text,
};
use crate::metadata_model::xml::Element;
use ibcmd_format_schema::{FieldId, configuration as cfg};
use ibcmd_ir::ir::IrValue;
use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout;

/// The row taken apart: its identity, the seven sections' contained objects
/// and slots, and the properties tuple.
struct RootRow<T> {
    uuid: String,
    /// (section class id, contained object id), in stored order.
    contained: Vec<(&'static str, String)>,
    /// (kind, uuids) of every non-empty slot, in stored order.
    objects: Vec<(&'static str, Vec<String>)>,
    tuple: T,
    shape: ConfigurationShape,
    properties_header: Header,
    default_constants_form: Option<String>,
}

fn identity_of(node: &Brace) -> Result<String> {
    // `{1,0,<uuid>}`
    let items = list(node)?;
    if items.len() != 3 || atom(item(items, 0)?)? != "1" || atom(item(items, 1)?)? != "0" {
        bail!("not an object identity: {}", short(node));
    }
    Ok(atom(item(items, 2)?)?.to_ascii_lowercase())
}

/// The stored shape of a Configuration row's properties tuple: `{76,...}`
/// for a configuration kept in compatibility 8.5 or later.
#[doc(hidden)]
pub fn stored_shape(row: &Brace) -> Result<ConfigurationShape> {
    Ok(read_row(row)?.shape)
}

/// V79 shares the V76 field layout but requires the 8.5.4 service profile.
#[doc(hidden)]
pub fn stored_shape_and_v79(row: &Brace) -> Result<(ConfigurationShape, bool)> {
    let root = read_row(row)?;
    let v79 =
        root.tuple.first().and_then(Brace::as_atom) == Some(ConfigurationRecordLayout::V79_TAG);
    Ok((root.shape, v79))
}

/// The configuration uuid the `root` row names: `{2,<uuid>,...}`.
#[doc(hidden)]
pub fn root_configuration_uuid(row: &Brace) -> Result<String> {
    let items = list(row)?;
    if atom(item(items, 0)?)? != "2" {
        bail!("the root row does not open with 2");
    }
    Ok(atom(item(items, 1)?)?.to_ascii_lowercase())
}

/// Identities reserved by the configuration sections, including the module group.
#[doc(hidden)]
pub fn configuration_section_ids(row: &Brace) -> Result<Vec<String>> {
    Ok(read_row(row)?
        .contained
        .into_iter()
        .map(|(_, id)| id)
        .collect())
}

/// Bind the module-group owner to the configuration descriptor named by `root`.
#[doc(hidden)]
pub fn configuration_module_group(row: &Brace, configuration: &str) -> Result<String> {
    let root = read_row(row)?;
    if root.uuid != configuration {
        bail!("configuration descriptor identity mismatch");
    }
    root.contained
        .into_iter()
        .find_map(|(class, id)| (class == super::MODULE_GROUP_CLASS_ID).then_some(id))
        .ok_or_else(|| anyhow!("configuration descriptor lacks its module group"))
}

fn read_row(row: &Brace) -> Result<RootRow<&[Brace]>> {
    read_descriptor(row, false)
}

fn read_descriptor(row: &Brace, export: bool) -> Result<RootRow<&[Brace]>> {
    let items = list(row)?;
    if atom(item(items, 0)?)? != "2" {
        bail!("the Configuration row does not open with 2");
    }
    let uuid = atom(item(list(item(items, 1)?)?, 0)?)?.to_ascii_lowercase();
    let count = number(item(items, 2)?)? as usize;
    let omitted = SECTIONS
        .len()
        .checked_sub(count)
        .ok_or_else(|| anyhow!("the Configuration row holds {count} sections"))?;
    if (!export && omitted != 0) || omitted > 1 || items.len() != 3 + count + 1 {
        bail!(
            "the Configuration row holds {count} sections in {} members; every corpus has 7 in 11 or 6 in 10",
            items.len()
        );
    }
    let mut contained = Vec::with_capacity(SECTIONS.len());
    let mut objects = Vec::new();
    let mut tuple = None;
    let mut properties_header = None;
    let mut default_constants_form = None;
    for (index, section) in SECTIONS.iter().enumerate() {
        if index >= count {
            contained.push((
                section.class_id,
                super::derived_contained_object_id(&uuid, section.class_id),
            ));
            continue;
        }
        let node = list(item(items, 3 + index)?)?;
        let class_id = atom(item(node, 0)?)?;
        if class_id != section.class_id {
            bail!(
                "section {index} is {class_id}, expected {}",
                section.class_id
            );
        }
        let body = list(item(node, 1)?)?;
        // (contained object id, slot count at, first slot at, slot list)
        let (object_id, members): (String, &[Brace]) = match section.wrapper {
            Wrapper::Properties => {
                if atom(item(body, 0)?)? != "1" {
                    bail!("the properties section does not open with 1");
                }
                let properties = list(item(body, 1)?)?;
                tuple = Some(properties);
                // The properties header is keyed by the module group.
                let first = list(item(properties, 1)?)?;
                if atom(item(first, 0)?)? != "0" {
                    bail!("the Configuration header wrapper does not open with 0");
                }
                let head = header(item(first, 1)?)?;
                let object_id = head.uuid.to_ascii_lowercase();
                properties_header = Some(head);
                (object_id, &body[2..])
            }
            Wrapper::Directory => {
                if atom(item(body, 0)?)? != "6" {
                    bail!("the directory section does not open with 6");
                }
                let inner = list(item(body, 1)?)?;
                if atom(item(inner, 0)?)? != "1" {
                    bail!("the directory section body does not open with 1");
                }
                let identity = list(item(inner, 1)?)?;
                let [_, form] = identity else {
                    bail!("invalid directory identity for Configuration.DefaultConstantsForm");
                };
                let id = atom(form)?.to_ascii_lowercase();
                if id != NIL_UUID {
                    if !crate::metadata_model::types::is_uuid(&id) {
                        bail!("Configuration.DefaultConstantsForm has invalid UUID {id}");
                    }
                    default_constants_form = Some(id);
                }
                (identity_of(item(identity, 0)?)?, &inner[2..])
            }
            Wrapper::Zero => {
                if atom(item(body, 0)?)? != "1" {
                    bail!("section {index} does not open with 1");
                }
                let identity = list(item(body, 1)?)?;
                if atom(item(identity, 0)?)? != "0" {
                    bail!("section {index} identity does not open with 0");
                }
                (identity_of(item(identity, 1)?)?, &body[2..])
            }
            Wrapper::Direct => {
                if atom(item(body, 0)?)? != "1" {
                    bail!("section {index} does not open with 1");
                }
                let identity = list(item(body, 1)?)?;
                (identity_of(item(identity, 0)?)?, &body[2..])
            }
        };
        contained.push((section.class_id, object_id));
        let slot_count = number(item(members, 0)?)? as usize;
        let slots = &members[1..];
        if slots.len() != slot_count {
            bail!(
                "section {index} declares {slot_count} slots and holds {}",
                slots.len()
            );
        }
        for slot in slots {
            let slot = list(slot)?;
            let class_id = atom(item(slot, 0)?)?;
            let n = number(item(slot, 1)?)? as usize;
            let uuids = slot[2..]
                .iter()
                .map(|uuid| atom(uuid).map(str::to_ascii_lowercase))
                .collect::<Result<Vec<_>>>()?;
            if uuids.len() != n {
                bail!(
                    "slot {class_id} declares {n} objects and lists {}",
                    uuids.len()
                );
            }
            let known = section
                .slots
                .iter()
                .find(|candidate| candidate.class_id == class_id)
                .ok_or_else(|| anyhow!("section {index} has an unknown slot {class_id}"))?;
            if uuids.is_empty() {
                continue;
            }
            let kind = known.kind.ok_or_else(|| {
                anyhow!("slot {class_id}, which no XML kind fills, lists objects")
            })?;
            objects.push((kind, uuids));
        }
    }
    let tuple = tuple.ok_or_else(|| anyhow!("the Configuration row has no properties"))?;
    let shape = match (atom(item(tuple, 0)?)?, tuple.len()) {
        (tag, len) if export && ConfigurationRecordLayout::export_prefix(tag, len).is_some() => {
            ConfigurationShape::V68
        }
        ("67", 60) => ConfigurationShape::V67,
        ("68", 61) => ConfigurationShape::V68,
        ("76", 77) => ConfigurationShape::V76,
        // Validate the measured 8.5.4 four-member V79 suffix.
        (ConfigurationRecordLayout::V79_TAG, ConfigurationRecordLayout::V79_MEMBERS)
            if ibcmd_ir::v79_tail::parse_v79_tail(
                &tuple[ConfigurationRecordLayout::V79_TAIL_START..],
            )
            .is_ok() =>
        {
            ConfigurationShape::V76
        }
        (tag, len) => {
            bail!("a {{{tag},...}} properties tuple of {len} fields has no known reading")
        }
    };
    Ok(RootRow {
        uuid,
        contained,
        objects,
        tuple,
        shape,
        default_constants_form,
        properties_header: properties_header
            .ok_or_else(|| anyhow!("the Configuration row has no properties header"))?,
    })
}

/// A Configuration row a later platform staged, in the `{68}` shape, whose
/// extension compatibility mode (field 43) is the edition of that platform
/// while the compatibility mode (field 26) is the configuration's own: the
/// row [`decode`] used to refuse, because no corpus showed which of the two
/// the platform prints. The native export of such a stage shows it: field 26 is
/// `CompatibilityMode` and field 43 `ConfigurationExtensionCompatibilityMode`
/// (`Version8_3_24` and `Version8_3_27` for the БСП demo), and [`decode`] reads
/// the row that way on the platform that writes the shape. The pair of a `{67}`
/// row and this row appears in the
/// staged image of every native import of a configuration kept in an older
/// compatibility mode (`docs/apply/restructuring-check.md`, section 8.9): the
/// import leaves the compatibility mode alone (it decides the record
/// versions) and stores its own edition as the extension one.
///
/// Returns the row with field 43 set to field 26's value (which [`decode`]
/// accepts) and the value field 43 held, for the caller to put back into the
/// decoded `ConfigurationExtensionCompatibilityMode`. `None` when the row is
/// not of that kind (the fields agree, the extension mode is the older one,
/// the shape is another, the row is not a Configuration row): [`decode`] then
/// speaks for it. The comparison of a stage with a tree calls this to read the
/// row as the tree's `{67}`-shaped twin; the export reads the split row itself.
#[doc(hidden)]
pub fn fold_split_compatibility(row: &Brace) -> Option<(Brace, u32)> {
    let parsed = read_row(row).ok()?;
    if parsed.shape != ConfigurationShape::V68 {
        return None;
    }
    // Short codes belong only to the base descriptor. Its split is
    // already readable as-is, and copying a service code into the
    // extension slot would change its meaning or make it unreadable.
    let slot = cfg::property_slot(cfg::F_COMPATIBILITY_MODE)?;
    if cfg::ROOT_COMPATIBILITY_SENTINELS
        .from_brace(parsed.tuple.get(slot)?.as_atom()?)
        .is_some()
    {
        return None;
    }
    let compatibility = stored_compatibility(parsed.tuple).ok()?;
    let extension = packed(parsed.tuple, 43).ok()?;
    if extension <= compatibility {
        return None;
    }
    let section = SECTIONS
        .iter()
        .position(|section| matches!(section.wrapper, Wrapper::Properties))?;
    let mut folded = row.clone();
    let tuple = folded
        .as_list_mut()?
        .get_mut(3 + section)?
        .as_list_mut()?
        .get_mut(1)?
        .as_list_mut()?
        .get_mut(1)?
        .as_list_mut()?;
    *tuple.get_mut(43)? = Brace::atom(compatibility);
    Some((folded, extension))
}

/// (kind, uuid) of every object the configuration lists, in stored order.
pub fn top_level_objects(row: &Brace) -> Result<Vec<(String, String)>> {
    let row = read_row(row)?;
    Ok(flatten_top_level_objects(row.objects))
}

/// (kind, uuid) of every object the export reader admits, including
/// six-section historical roots whose omitted section identity is derived.
pub fn export_top_level_objects(row: &Brace) -> Result<Vec<(String, String)>> {
    let row = read_descriptor(row, true)?;
    Ok(flatten_top_level_objects(row.objects))
}

fn flatten_top_level_objects(objects: Vec<(&'static str, Vec<String>)>) -> Vec<(String, String)> {
    objects
        .into_iter()
        .flat_map(|(kind, uuids)| uuids.into_iter().map(move |uuid| (kind.to_string(), uuid)))
        .collect()
}

/// Updates the roster of a supported stored Configuration descriptor while keeping
/// its properties, contained identities and CF footer. Use only after the
/// tree comparison proves that the roster is the entire change.
pub fn replace_child_roster(stored: &[u8], compiled: &[u8]) -> Result<Vec<u8>> {
    let mut row = parse_row(stored)?;
    let desired_row = parse_row(compiled)?;
    let current = read_row(&row)?;
    let desired = read_row(&desired_row)?;
    if current.uuid != desired.uuid
        || current.contained != desired.contained
        || current.default_constants_form != desired.default_constants_form
        || serialize_row(&row) != stored
    {
        bail!("Configuration roster replacement requires a matching stored descriptor");
    }
    let mut objects = desired.objects.into_iter().collect::<BTreeMap<_, _>>();
    let [_, _, _, sections @ .., _] = row.as_list_mut().unwrap().as_mut_slice() else {
        unreachable!("read_row validated the Configuration row");
    };
    for (node, section) in sections.iter_mut().zip(SECTIONS) {
        let [_, body, ..] = node.as_list_mut().unwrap().as_mut_slice() else {
            unreachable!("read_row validated the section");
        };
        let body = if matches!(section.wrapper, Wrapper::Directory) {
            let [_, inner, ..] = body.as_list_mut().unwrap().as_mut_slice() else {
                unreachable!("read_row validated the directory section");
            };
            inner
        } else {
            body
        };
        let [_, _, _, slots @ ..] = body.as_list_mut().unwrap().as_mut_slice() else {
            unreachable!("read_row validated the section slots");
        };
        let mut seen = BTreeSet::new();
        for slot in slots {
            let [class, ..] = slot.as_list().unwrap() else {
                unreachable!("read_row validated the collection");
            };
            let class_id = class.as_atom().unwrap();
            if !seen.insert(class_id.to_string()) {
                bail!("duplicate Configuration collection {class_id}");
            }
            let Some(kind) = section
                .slots
                .iter()
                .find(|spec| spec.class_id == class_id)
                .and_then(|spec| spec.kind)
            else {
                continue;
            };
            let ids = objects.remove(kind).unwrap_or_default();
            let mut members = vec![class.clone(), Brace::num(ids.len() as i64)];
            members.extend(ids.iter().map(|id| Brace::uuid(id)));
            *slot = Brace::List(members);
        }
    }
    if !objects.is_empty() {
        bail!("the stored Configuration has no slot for a compiled child collection");
    }
    Ok(serialize_row(&row))
}

/// Replaces only the named top-level child collections in a stored `Configuration`
/// descriptor, keeping all other collections, properties, contained identities,
/// and CF footer untouched.
pub fn patch_root_collections(
    stored: &[u8],
    updates: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<u8>> {
    let mut row = parse_row(stored)?;
    let _ = read_row(&row)?;
    let mut remaining = updates.clone();
    let [_, _, _, sections @ .., _] = row.as_list_mut().unwrap().as_mut_slice() else {
        unreachable!("read_row validated the Configuration row");
    };
    for (node, section) in sections.iter_mut().zip(SECTIONS) {
        let [_, body, ..] = node.as_list_mut().unwrap().as_mut_slice() else {
            unreachable!("read_row validated the section");
        };
        let body = if matches!(section.wrapper, Wrapper::Directory) {
            let [_, inner, ..] = body.as_list_mut().unwrap().as_mut_slice() else {
                unreachable!("read_row validated the directory section");
            };
            inner
        } else {
            body
        };
        let [_, _, _, slots @ ..] = body.as_list_mut().unwrap().as_mut_slice() else {
            unreachable!("read_row validated the section slots");
        };
        let mut seen = BTreeSet::new();
        for slot in slots {
            let [class, ..] = slot.as_list().unwrap() else {
                unreachable!("read_row validated the collection");
            };
            let class_id = class.as_atom().unwrap();
            if !seen.insert(class_id.to_string()) {
                bail!("duplicate Configuration collection {class_id}");
            }
            let Some(kind) = section
                .slots
                .iter()
                .find(|spec| spec.class_id == class_id)
                .and_then(|spec| spec.kind)
            else {
                continue;
            };
            let Some(ids) = remaining.remove(kind) else {
                continue;
            };
            let mut members = vec![class.clone(), Brace::num(ids.len() as i64)];
            members.extend(ids.iter().map(|id| Brace::uuid(id)));
            *slot = Brace::List(members);
        }
    }
    if !remaining.is_empty() {
        let missing: Vec<&str> = remaining.keys().map(String::as_str).collect();
        bail!(
            "the stored Configuration has no slot for child collection(s): {}",
            missing.join(", ")
        );
    }
    Ok(serialize_row(&row))
}

/// Top-level `{<class_id>, <count>, <uuid>...}` child collections inside a
/// `Configuration` root descriptor across all sections, mapped via
/// `root_class_kinds()`. Returns an empty list for non-Configuration rows.
pub fn root_collection_groups(
    row: &Brace,
) -> Vec<crate::metadata_model::export::names::OwnedGroup> {
    let Some(items) = row.as_list() else {
        return Vec::new();
    };
    if items
        .first()
        .and_then(Brace::as_atom)
        .and_then(|v| v.parse::<u8>().ok())
        != Some(2)
        || items.len() < 5
    {
        return Vec::new();
    }
    let Some(section_count) = items
        .get(2)
        .and_then(Brace::as_atom)
        .and_then(|v| v.parse::<usize>().ok())
    else {
        return Vec::new();
    };
    if section_count != items.len() - 4 {
        return Vec::new();
    }
    let class_map: std::collections::HashMap<&str, &'static str> =
        crate::metadata_model::export::names::root_class_kinds()
            .iter()
            .copied()
            .collect();
    let mut seen_classes = BTreeSet::new();
    let mut out = Vec::new();
    for section in &items[3..3 + section_count] {
        let Some(body) = section
            .as_list()
            .and_then(|node| node.get(1))
            .and_then(Brace::as_list)
        else {
            continue;
        };
        let slots_container = match body
            .first()
            .and_then(Brace::as_atom)
            .and_then(|v| v.parse::<u8>().ok())
        {
            Some(6) => body.get(1).and_then(Brace::as_list),
            Some(1) => Some(body),
            _ => None,
        };
        let Some(slots_container) = slots_container else {
            continue;
        };
        if slots_container.len() <= 3 {
            continue;
        }
        for slot in &slots_container[3..] {
            let Some(members) = slot.as_list() else {
                continue;
            };
            let Some(class_id) = members.first().and_then(Brace::as_atom) else {
                continue;
            };
            let Some(&kind) = class_map.get(class_id) else {
                continue;
            };
            let Some(count) = members
                .get(1)
                .and_then(Brace::as_atom)
                .and_then(|v| v.parse::<usize>().ok())
            else {
                return Vec::new();
            };
            if members.len() < 2
                || count != members.len() - 2
                || !members[2..].iter().all(|m| m.as_atom().is_some())
            {
                return Vec::new();
            }
            if !seen_classes.insert(class_id) {
                return Vec::new();
            }
            out.push(crate::metadata_model::export::names::OwnedGroup {
                class: class_id.to_owned(),
                kind,
                members: members[2..]
                    .iter()
                    .filter_map(Brace::as_atom)
                    .map(str::to_ascii_lowercase)
                    .collect(),
            });
        }
    }
    out
}

/// Removes the given UUIDs (lower-cased) from any `Configuration` root
/// collection whose metadata kind is in `allowed_kinds`, keeping each slot's
/// count in step.
pub fn remove_root_collection_members(
    row: &mut Brace,
    remove: &std::collections::HashSet<String>,
    allowed_kinds: &[&str],
) -> usize {
    let Some(items) = row.as_list_mut() else {
        return 0;
    };
    if items
        .first()
        .and_then(Brace::as_atom)
        .and_then(|v| v.parse::<u8>().ok())
        != Some(2)
        || items.len() < 5
    {
        return 0;
    }
    let Some(section_count) = items
        .get(2)
        .and_then(Brace::as_atom)
        .and_then(|v| v.parse::<usize>().ok())
    else {
        return 0;
    };
    if section_count != items.len() - 4 {
        return 0;
    }
    let class_map: std::collections::HashMap<&str, &'static str> =
        crate::metadata_model::export::names::root_class_kinds()
            .iter()
            .copied()
            .collect();
    let mut removed_total = 0usize;
    for section in &mut items[3..3 + section_count] {
        let Some(body) = section
            .as_list_mut()
            .and_then(|node| node.get_mut(1))
            .and_then(Brace::as_list_mut)
        else {
            continue;
        };
        let is_dir = body
            .first()
            .and_then(Brace::as_atom)
            .and_then(|v| v.parse::<u8>().ok())
            == Some(6);
        let is_body = body
            .first()
            .and_then(Brace::as_atom)
            .and_then(|v| v.parse::<u8>().ok())
            == Some(1);
        let slots_container = if is_dir {
            body.get_mut(1).and_then(Brace::as_list_mut)
        } else if is_body {
            Some(body)
        } else {
            None
        };
        let Some(slots_container) = slots_container else {
            continue;
        };
        if slots_container.len() <= 3 {
            continue;
        }
        for slot in &mut slots_container[3..] {
            let Some(members) = slot.as_list_mut() else {
                continue;
            };
            let Some(class_id) = members.first().and_then(Brace::as_atom) else {
                continue;
            };
            let Some(&kind) = class_map.get(class_id) else {
                continue;
            };
            if !allowed_kinds.contains(&kind) {
                continue;
            }
            let Some(count) = members
                .get(1)
                .and_then(Brace::as_atom)
                .and_then(|v| v.parse::<usize>().ok())
            else {
                continue;
            };
            if members.len() < 2
                || count != members.len() - 2
                || !members[2..].iter().all(|m| m.as_atom().is_some())
            {
                continue;
            }
            let before = members.len() - 2;
            let mut index = 0usize;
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
            removed_total += before - after;
        }
    }
    removed_total
}

/// Configuration facts used by service-information writers. The root UUID
/// identifies the configuration; its properties header identifies the
/// contained module group and must not replace that UUID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationServiceFacts {
    pub uuid: String,
    /// The contained properties/module-group identity owns Configuration assets.
    pub module_group_uuid: String,
    pub default_language_uuid: String,
    pub name: String,
    pub synonym: Brace,
    pub include_help_in_contents: bool,
    pub compatibility: u32,
    /// Top-level child groups in the shared XML metadata order. Each group
    /// retains the descriptor's own object order.
    pub children: Vec<(String, Vec<String>)>,
}

pub fn configuration_service_facts(row: &Brace) -> Result<ConfigurationServiceFacts> {
    let root = read_row(row)?;
    let mut children = Vec::with_capacity(root.objects.len());
    let mut seen = BTreeSet::new();
    for (kind, objects) in root.objects {
        let (rank, _) = ibcmd_schema::configuration_root::child_xml_kind(kind)
            .ok_or_else(|| anyhow!("no XML metadata order for {kind}"))?;
        if !seen.insert(kind) {
            bail!("two slots list {kind} objects");
        }
        children.push((rank, kind.to_owned(), objects));
    }
    children.sort_by_key(|(rank, _, _)| *rank);
    let module_group_uuid = root.properties_header.uuid.to_ascii_lowercase();
    let group = ibcmd_core::identity::ObjectUuid::parse(&module_group_uuid)
        .map_err(|_| anyhow!("Configuration module group has an invalid UUID"))?;
    if group.to_string() == NIL_UUID || module_group_uuid == root.uuid {
        bail!("Configuration module group identity is nil or aliases the root");
    }
    if children
        .iter()
        .any(|(_, _, objects)| objects.iter().any(|object| object == &module_group_uuid))
    {
        bail!("Configuration module group conflicts with a declared descriptor identity");
    }
    Ok(ConfigurationServiceFacts {
        uuid: root.uuid,
        module_group_uuid,
        default_language_uuid: atom(item(
            root.tuple,
            ibcmd_schema::configuration_root::DEFAULT_LANGUAGE_SLOT,
        )?)?
        .to_ascii_lowercase(),
        name: root.properties_header.name,
        synonym: root.properties_header.synonym,
        include_help_in_contents: include_help_flag(root.tuple)?.parse()?,
        compatibility: stored_compatibility(root.tuple)?,
        children: children
            .into_iter()
            .map(|(_, kind, objects)| (kind, objects))
            .collect(),
    })
}

/// Stored `Version` and `Comment` strings of a `Configuration` root descriptor.
pub fn configuration_version_and_comment(row: &Brace) -> Result<(String, String)> {
    let root = read_row(row)?;
    let version = string(item(root.tuple, 15)?)?.to_owned();
    Ok((version, root.properties_header.comment))
}

/// What the Configuration row contributes to a name index: itself (under
/// the name `Configuration`, as the tree's index keys it). The objects it
/// lists are named by their own rows; `top_level_objects` says which rows
/// those are.
pub(crate) fn names(row: &Brace) -> Result<ObjectNames> {
    Ok(configuration_names(read_descriptor(row, true)?.uuid))
}

fn configuration_names(uuid: String) -> ObjectNames {
    ObjectNames {
        uuid,
        full_name: "Configuration".to_string(),
        ..ObjectNames::default()
    }
}

/// Keep the validated roster, header and property tuple while the objects
/// named by this configuration contribute their own names to the index.
pub struct PreparedConfiguration(RootRow<Vec<Brace>>);

impl PreparedConfiguration {
    pub fn prepare(row: &Brace) -> Result<(ObjectNames, Self)> {
        let parsed = read_descriptor(row, true)?;
        let names = configuration_names(parsed.uuid.clone());
        Ok((
            names,
            Self(RootRow {
                tuple: parsed.tuple.to_vec(),
                uuid: parsed.uuid,
                contained: parsed.contained,
                objects: parsed.objects,
                shape: parsed.shape,
                properties_header: parsed.properties_header,
                default_constants_form: parsed.default_constants_form,
            }),
        ))
    }

    /// Custom colours in Style.xml lose their names when the selected
    /// default style has been deleted. An unset default has no such effect.
    pub fn default_style_uuid(&self) -> Option<&str> {
        self.0
            .tuple
            .get(cfg::property_slot(cfg::F_DEFAULT_STYLE)?)?
            .as_atom()
    }

    pub fn render(&self, context: &ExportContext) -> Result<String> {
        let element = decode_parts(&self.0, context)?;
        Ok(crate::metadata_model::export::write_document(
            &element,
            &context.version,
        ))
    }
}

/// Fields 67 and 68 of an 8.5 `{76,...}` tuple: `0,0` where БСП 3.2.1.356
/// (8.5.1.1150) keeps `OpenDataInTabs` and `Use`, `1,1` in the configuration
/// 8.5.1.1529 saved from an XML 2.20 tree, which names neither property
/// (`home_page/one_column_v85/input.cf`, `_onecdec/make_home_page_fixtures.py`):
/// the values 8.5 gives a configuration without them, which it prints for a
/// `{68,...}` tuple as `OpenDataInDialogs` and `DontUse` (ERP УХ under
/// 8.5.1.1150). Which of the two fields holds which property is not known;
/// Any other pair is refused.
fn v76_window_migration(tuple: &[Brace]) -> Result<cfg::WindowMigration> {
    let first = serialize(item(tuple, 67)?).replace("\r\n", "");
    let second = serialize(item(tuple, 68)?).replace("\r\n", "");
    cfg::WindowMigration::from_stored(&first, &second).ok_or_else(|| {
        anyhow!("Configuration fields 67, 68 hold {first}, {second}; no known configuration does")
    })
}

/// A field the compiler writes as a constant: checked, not decoded.
fn expect(tuple: &[Brace], index: usize, expected: &str) -> Result<()> {
    let found = serialize(item(tuple, index)?).replace("\r\n", "");
    if found != expected {
        bail!(
            "Configuration field {index} holds {found}; every known configuration holds {expected}"
        );
    }
    Ok(())
}

/// Configuration Content follows the explicit export policy. The general
/// ExportResolver permits raw IDs for a number of unrelated metadata lists.
struct RootResolver<'a>(&'a crate::metadata_model::export::NameIndex);

impl ibcmd_ir::RefResolver for RootResolver<'_> {
    fn uuid_of(&self, _name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, uuid: &str) -> Option<&str> {
        self.0.name(uuid)
    }

    fn allow_raw_unresolved_refs(&self) -> bool {
        self.0.raw_unresolved_refs()
    }

    fn absent_object(&self, uuid: &str) -> Option<bool> {
        self.0.absent_object(uuid)
    }
}

fn flag(tuple: &[Brace], index: usize) -> Result<&'static str> {
    match atom(item(tuple, index)?)? {
        "0" => Ok("false"),
        "1" => Ok("true"),
        other => bail!("Configuration field {index} holds {other}, not a flag"),
    }
}

fn include_help_flag(tuple: &[Brace]) -> Result<&'static str> {
    flag(tuple, 13)
}

/// `80324` -> `Version8_3_24`, `1` -> `Version8_1`.
#[doc(hidden)]
pub fn version_text(value: u32) -> String {
    CompatibilityMode::from_stored(value)
        .map(CompatibilityMode::xml_name)
        .unwrap_or_else(|_| value.to_string())
}

fn packed(tuple: &[Brace], index: usize) -> Result<u32> {
    let value = atom(item(tuple, index)?)?;
    value
        .parse::<u32>()
        .ok()
        .filter(|value| CompatibilityMode::from_stored(*value).is_ok())
        .ok_or_else(|| anyhow!("Configuration field {index} holds {value}, not a platform version"))
}

fn stored_compatibility(tuple: &[Brace]) -> Result<u32> {
    let slot = cfg::property_slot(cfg::F_COMPATIBILITY_MODE)
        .ok_or_else(|| anyhow!("missing compatibility slot"))?;
    if let Some(name) = cfg::ROOT_COMPATIBILITY_SENTINELS
        .from_brace(atom(item(tuple, slot)?)?)
        .and_then(|entry| entry.xml)
    {
        return CompatibilityMode::from_xml(name)
            .map(CompatibilityMode::packed)
            .context("unknown Configuration.CompatibilityMode sentinel");
    }
    packed(tuple, slot)
}

/// The top-level objects by kind in `<ChildObjects>` order, as XML elements.
fn child_objects<T>(row: &RootRow<T>, context: &ExportContext) -> Result<Element> {
    let mut groups = Vec::with_capacity(row.objects.len());
    let mut seen = BTreeSet::new();
    for (kind, uuids) in &row.objects {
        let (order, _) = ibcmd_schema::configuration_root::child_xml_kind(kind)
            .ok_or_else(|| anyhow!("no corpus shows where {kind} objects are listed"))?;
        if !seen.insert(*kind) {
            bail!("two slots list {kind} objects");
        }
        groups.push((order, *kind, uuids));
    }
    groups.sort_by_key(|(order, _, _)| *order);
    let mut element = el("ChildObjects");
    for (_, kind, uuids) in groups {
        for uuid in uuids {
            let full = context
                .names
                .name(uuid)
                .ok_or_else(|| anyhow!("no name for the {kind} {uuid}"))?;
            let name = full
                .strip_prefix(kind)
                .and_then(|rest| rest.strip_prefix('.'))
                // CommonAttribute's declared top-level name may itself
                // contain a period (the root collection proves ownership).
                .filter(|name| {
                    if matches!(
                        kind,
                        ibcmd_schema::common_attribute::KIND
                            | ibcmd_schema::metadata_kind::COMMON_FORM_KIND
                    ) {
                        ibcmd_1c_text::is_source_path_segment(name)
                    } else {
                        !name.is_empty() && !name.contains('.')
                    }
                })
                .ok_or_else(|| anyhow!("{uuid} is {full}, not a top-level {kind}"))?;
            element.children.push(leaf(kind, name));
        }
    }
    Ok(element)
}

/// Decodes the Configuration row into its `<Configuration>` element.
pub(crate) fn decode(row: &Brace, context: &ExportContext) -> Result<Element> {
    decode_parts(&read_descriptor(row, true)?, context)
}

fn mobile_urls(node: &Brace) -> Result<Element> {
    let [count, entries @ ..] = list(node)? else {
        bail!("missing URL count");
    };
    if usize::try_from(number(count)?)? != entries.len() {
        bail!("mobile URL count mismatch");
    }
    let mut urls = el("MobileApplicationURLs");
    for entry in entries {
        let [marker, class, payload] = list(entry)? else {
            bail!("expected a typed mobile URL");
        };
        if string(marker)? != cfg::MOBILE_URL_MARKER || atom(class)? != cfg::MOBILE_URL_CLASS_ID {
            bail!("unknown mobile URL class");
        }
        let [version, url, android, ios, windows] = list(payload)? else {
            bail!("unknown mobile URL shape");
        };
        if atom(version)? != cfg::MOBILE_URL_REVISION {
            bail!("unknown mobile URL revision");
        }
        let boolean = |node: &Brace| {
            let value = atom(node)?;
            ibcmd_1c_text::parse_1c_bool_flag(value)
                .map(ibcmd_1c_text::xml_bool)
                .ok_or_else(|| anyhow!("invalid mobile URL flag {value}"))
        };
        urls.children.push(
            el("v8:Value")
                .attr("type", cfg::MOBILE_URL_TYPE)
                .child(leaf("app:baseUrl", string(url)?))
                .child(leaf("app:useAndroid", boolean(android)?))
                .child(leaf("app:useIOS", boolean(ios)?))
                .child(leaf("app:useWindows", boolean(windows)?)),
        );
    }
    Ok(urls)
}

fn decode_parts(parsed: &RootRow<impl AsRef<[Brace]>>, context: &ExportContext) -> Result<Element> {
    let tuple = parsed.tuple.as_ref();
    let promoted = super::complete_export_prefix(tuple)?;
    let t = promoted.as_deref().unwrap_or(tuple);
    let shape = parsed.shape;
    let xml_2_21 = context.is_xml_2_21();
    // The platform the tree is written for reads the tuple shapes up to the
    // one it writes itself.
    let platform = context.platform();
    let own_shape = ConfigurationShape::for_compatibility(platform.compatibility_packed());
    // Eleven native XML 2.20 exports retain a V76 root after writing
    // 8.3.27-compatible objects with 8.5. The older reader can reproduce
    // Taxi with dialog defaults and no captions. Never discard 8.5 text,
    // newer modes or a configuration that actually requires 8.5.
    let legacy_projection = shape == ConfigurationShape::V76
        && own_shape == ConfigurationShape::V68
        && atom(item(t, 0)?)? == ConfigurationRecordLayout::V79_TAG
        && matches!(stored_compatibility(t)?, 80327 | VERSION_8_1_PACKED)
        && v76_window_migration(t)? == cfg::WindowMigration::DIALOGS
        && ConfigurationRecordLayout::is_legacy_projection_854(
            atom(item(t, ConfigurationRecordLayout::INTERFACE_MODE)?)?,
            atom(item(t, ConfigurationRecordLayout::V76_INTERFACE_MODE)?)?,
            &serialize(item(t, ConfigurationRecordLayout::V76_CAPTION)?),
            &serialize(item(t, ConfigurationRecordLayout::V76_SHORT_CAPTION)?),
        );
    let projected = legacy_projection
        || shape == ConfigurationShape::V76
            && own_shape == ConfigurationShape::V68
            && stored_compatibility(t)? == 80327
            && v76_window_migration(t)? == cfg::WindowMigration::DIALOGS
            && ConfigurationRecordLayout::is_8327_projection(
                &context.version,
                atom(item(t, ConfigurationRecordLayout::INTERFACE_MODE)?)?,
                atom(item(t, ConfigurationRecordLayout::V76_INTERFACE_MODE)?)?,
                &serialize(item(t, ConfigurationRecordLayout::V76_CAPTION)?),
                &serialize(item(t, ConfigurationRecordLayout::V76_SHORT_CAPTION)?),
            );
    if shape > own_shape && !projected {
        bail!(
            "{platform} does not read a configuration kept in compatibility {}",
            if shape == ConfigurationShape::V76 {
                "8.5"
            } else {
                "newer than its own"
            }
        );
    }

    let v79 = t.first().and_then(Brace::as_atom) == Some(ConfigurationRecordLayout::V79_TAG);
    let schema = shape.schema(v79);
    let nil = NIL_UUID;
    // Preserve the original constant checks outside full exports and for
    // unresolvable or malformed references in these formerly empty slots.
    for (id, default) in [
        (cfg::F_DEFAULT_INTERFACE, nil),
        (cfg::F_ADDITIONAL_DICTIONARIES, "{0,0}"),
    ] {
        let slot = cfg::property_slot(id).ok_or_else(|| anyhow!("missing slot for {}", id.0))?;
        if let Err(error) = expect(t, slot, default) {
            let spec = schema
                .field(id)
                .ok_or_else(|| anyhow!("missing field {}", id.0))?;
            if !context.names.full_reference_export()
                || ibcmd_ir::brace_codec::decode_record_field(
                    item(t, slot)?,
                    spec,
                    &RootResolver(&context.names),
                )
                .is_err()
            {
                return Err(error);
            }
        }
    }
    for (index, expected) in [(20, "{0,0}"), (42, "\"\""), (44, "1"), (49, "1"), (58, "1")] {
        expect(t, index, expected)?;
    }
    match shape {
        ConfigurationShape::V67 => {}
        ConfigurationShape::V68 => {}
        ConfigurationShape::V76 => {
            expect(t, 61, "0")?;
            // 67 and 68 are read below (`v76_window_migration`).
            v76_window_migration(t)?;
        }
    }

    // The header, keyed by the module group, was checked by read_row.
    let head = &parsed.properties_header;

    // A physical V67 with a separately stored extension compatibility
    // also projects the reader edition on 8.3.27. Keep promoted tuples
    // and other unmeasured splits outside this exception.
    let compat_26 = stored_compatibility(t)?;
    let compat_43 = packed(t, 43)?;
    let split_v67 = promoted.is_none()
        && shape == ConfigurationShape::V67
        && platform.compatibility_packed() == 80327
        && (compat_26, compat_43) == (80312, 80310);
    // V79 can retain the 8.5.4 extension mode on an 8.3.27 base.
    // The 2.21 reader accepts the shape directly. The 2.20 reader
    // still requires the interface, window and caption checks above.
    let retained_v79 = v79
        && compat_43 == 80504
        && (legacy_projection
            || compat_26 == 80327 && (projected || platform.compatibility_packed() == 80501));
    if compat_26 != compat_43
        && !split_v67
        && shape != ConfigurationShape::V68
        && !(projected && compat_43 == 80501)
        && !retained_v79
        && !(shape == ConfigurationShape::V76 && shape == own_shape && compat_43 > compat_26)
    {
        bail!("unexpected split compatibility {compat_26}/{compat_43} for {shape:?}");
    }
    // A V68 configuration staged by 8.5.1 for 8.3.27 retains the
    // writer's extension mode. The complete native 2.20 root projects
    // that mode to the reader's edition (corpus-group-behavior-combinations).
    let retained_extension = retained_v79
        || promoted.is_none()
            && (shape == ConfigurationShape::V68 || projected)
            && (compat_26, compat_43) == (80327, 80501)
            && compat_26 == platform.compatibility_packed();
    let required = compat_26.max(compat_43);
    if required > platform.compatibility_packed() && !retained_extension {
        let hint = ibcmd_platform::known()?
            .into_iter()
            .find(|release| !release.is_exact_build() && release.compatibility_packed() == required)
            .map(|release| format!(". Specify --platform {release}"))
            .unwrap_or_default();
        bail!(
            "compatibility {required} is newer than the platform the tree is written for ({platform}){hint}"
        );
    }
    let extension_compatibility = platform.compatibility_mode();

    // 8.5.4 keeps the legacy design-time links in storage, but
    // publishes an empty Content in both ordinary and managed modes.
    let elevated_legacy = shape == ConfigurationShape::V76
        && platform.compatibility_packed() == 80504
        && compat_26 == 80327
        && ConfigurationRecordLayout::is_legacy_interface(
            atom(item(t, ConfigurationRecordLayout::INTERFACE_MODE)?)?,
            atom(item(t, ConfigurationRecordLayout::V76_INTERFACE_MODE)?)?,
        );

    // Mobile functionalities, and the permission fields derived from them.
    let table = list(item(t, 53)?)?;
    if atom(item(table, 0)?)? != "2" {
        bail!("the mobile functionality table does not open with 2");
    }
    let pairs = number(item(table, 1)?)? as usize;
    let physical_v67 = shape == ConfigurationShape::V67 && promoted.is_none();
    let legacy_short_table = shape == ConfigurationShape::V67 && pairs == FUNCTIONALITIES.len() - 1;
    let expected_pairs = if legacy_short_table {
        FUNCTIONALITIES.len() - 1
    } else {
        FUNCTIONALITIES.len()
    };
    if pairs != expected_pairs || table.len() < 2 + pairs + 1 {
        bail!(
            "the mobile functionality table holds {pairs} pairs in {} members",
            table.len()
        );
    }
    let mut used = BTreeSet::new();
    for ((id, _), pair) in FUNCTIONALITIES.iter().zip(&table[2..2 + pairs]) {
        let fields = list(pair)?;
        if physical_v67 && !matches!(fields, [_, _]) {
            bail!("mobile functionality {id} must be an id and flag pair");
        }
        if number(item(fields, 0)?)? != i64::from(*id) {
            bail!("mobile functionality {id} is out of order: {}", short(pair));
        }
        match atom(item(fields, 1)?)? {
            "0" => {}
            "1" => {
                used.insert(*id);
            }
            other => bail!("mobile functionality {id} holds {other}"),
        }
    }
    let tail_start = ibcmd_schema::configuration_mobile::functionality_tail_start(pairs)
        .ok_or_else(|| anyhow!("mobile pair count overflow"))?;
    let tail = table
        .get(tail_start..)
        .ok_or_else(|| anyhow!("missing mobile tail"))?;
    let mut messages = Vec::new();
    if legacy_short_table {
        let [flag] = tail else {
            bail!("legacy mobile tail has extra members");
        };
        let enabled = crate::metadata_model::export::values::bool_text(flag)?.parse::<bool>()?;
        if enabled {
            used.insert(41);
        }
    } else {
        let [count, records @ ..] = tail else {
            bail!("missing mobile message count");
        };
        if usize::try_from(number(count)?)? != records.len() {
            bail!("mobile message count mismatch");
        }
        let mut seen = BTreeSet::new();
        for record in records {
            let [id, description] = list(record)? else {
                bail!("mobile message has unknown members");
            };
            let id = u32::try_from(number(id)?)?;
            let name = ibcmd_schema::configuration_mobile::PERMISSIONS
                .iter()
                .find_map(|(candidate, name)| (*candidate == id).then_some(*name))
                .ok_or_else(|| anyhow!("unknown mobile permission {id}"))?;
            if !seen.insert(id) {
                bail!("duplicate mobile permission {id}");
            }
            let [count, values @ ..] = list(description)? else {
                bail!("missing description count");
            };
            let mut languages = BTreeSet::new();
            let mut pairs = values.chunks_exact(2);
            for pair in pairs.by_ref() {
                let [lang, content] = pair else {
                    unreachable!()
                };
                let lang = string(lang)?;
                let _ = string(content)?;
                if lang.is_empty() || !languages.insert(lang) {
                    bail!("empty or duplicate description language");
                }
            }
            if !pairs.remainder().is_empty() || usize::try_from(number(count)?)? != languages.len()
            {
                bail!("description count mismatch");
            }
            messages.push((id, name, description));
        }
    }
    let permissions = permissions_of(&used);
    let legacy_permissions = legacy_permissions_of(&used);
    let descriptions = messages
        .iter()
        .map(|(id, _, description)| {
            ibcmd_schema::configuration_mobile::legacy_permission_id(*id)
                .map(|legacy| (legacy, *description))
                .ok_or_else(|| anyhow!("mobile permission has no measured legacy capability"))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let all_incoming = used.contains(&40);
    let expected_40 =
        serialize(&permission_table(&permissions, all_incoming, &descriptions)).replace("\r\n", "");
    let expected_permissions = permission_flags(&legacy_permissions, &descriptions);
    let stored_map = item(t, ConfigurationRecordLayout::PERMISSION_TABLE_SLOT)?;
    let stored_40 = serialize(stored_map).replace("\r\n", "");
    let stored_permissions = item(
        t,
        ibcmd_schema::configuration_mobile::LEGACY_PERMISSION_TABLE_FIELD,
    )?;
    // 8.5.4 reimports can omit the disabled Undefined key in a V79 base
    // map. Compare the complete numeric map, including key order and flags.
    let matches_map = |expected: &str, permissions: &BTreeSet<u32>, numeric_only: bool| {
        stored_40 == expected
            || (numeric_only
                && !all_incoming
                && descriptions.is_empty()
                && stored_map == &super::permission_map(permissions, false, &descriptions, true))
    };
    let current_map = matches_map(&expected_40, &permissions, physical_v67 || v79);

    let old_permissions = legacy_writer_permissions_of(&used);
    let old_expected_40 =
        serialize(&permission_table(&old_permissions, false, &BTreeMap::new())).replace("\r\n", "");
    let old_expected_permissions = legacy_writer_permission_flags(&old_permissions, &descriptions);
    let old_map = matches_map(&old_expected_40, &old_permissions, physical_v67);
    if !current_map && !old_map {
        bail!(
            "Configuration field 40 mobile permission map disagrees with the functionality table or has an unsupported key layout"
        );
    }
    if !(current_map && stored_permissions == &expected_permissions
        || old_map && stored_permissions == &old_expected_permissions)
    {
        bail!(
            "legacy mobile permission flags or descriptions disagree with the functionality table"
        );
    }
    let mut functionalities = el("UsedMobileApplicationFunctionalities");
    for (id, name) in FUNCTIONALITIES {
        functionalities.children.push(
            el("app:functionality")
                .child(leaf("app:functionality", name))
                .child(leaf(
                    "app:use",
                    if used.contains(&id) { "true" } else { "false" },
                )),
        );
    }

    for (_, name, description) in messages {
        functionalities.children.push(
            el("app:permissionMessage")
                .child(leaf("app:permission", name))
                .child(localized_element("app:description", description)?),
        );
    }

    // Incoming share request types.
    let share = list(item(t, 59)?)?;
    let share_count = number(item(share, 0)?)? as usize;
    if share.len() != 1 + share_count {
        bail!(
            "the share request types declare {share_count} and hold {}",
            share.len() - 1
        );
    }
    let mut share_types = el("AllowedIncomingShareRequestTypes");
    for entry in &share[1..] {
        let typed = list(entry)?;
        if string(item(typed, 0)?)? != "#" || atom(item(typed, 1)?)? != SHARE_REQUEST_TYPE_CLASS_ID
        {
            bail!("a share request type is not typed: {}", short(entry));
        }
        let payload = list(item(typed, 2)?)?;
        if payload.len() != 6 || atom(item(payload, 0)?)? != "0" {
            bail!("a share request type has no known shape: {}", short(entry));
        }
        share_types.children.push(
            el("v8:Value")
                .attr("type", "app:AllowedIncomingShareRequestType")
                .child(leaf("app:mime", string(item(payload, 1)?)?))
                .child(leaf("app:uti", string(item(payload, 2)?)?))
                .child(leaf("app:ext", string(item(payload, 3)?)?))
                .child(
                    leaf("app:processingVariant", atom(item(payload, 4)?)?)
                        .attr("type", "xs:decimal"),
                )
                .child(leaf(
                    "app:isCustom",
                    match atom(item(payload, 5)?)? {
                        "0" => "false",
                        "1" => "true",
                        other => bail!("a share request type's custom flag holds {other}"),
                    },
                )),
        );
    }

    let revision = if shape == ConfigurationShape::V67 {
        &cfg::V67
    } else {
        &schema.revision
    };
    let mut model = ibcmd_ir::brace_codec::decode_tuple_members_for_profile(
        t,
        schema,
        revision,
        &RootResolver(&context.names),
        crate::metadata_model::profile_for_version(&context.version)?,
    )?;
    // The 60-field V67 tuple predates BinaryDataBlockStorageUseMode; use its
    // schema-declared default when the revision did not populate it.
    if model
        .get(cfg::F_BINARY_DATA_BLOCK_STORAGE_USE_MODE)
        .is_none()
    {
        let (value_kind, default) =
            cfg::field_default(cfg::F_BINARY_DATA_BLOCK_STORAGE_USE_MODE)
                .ok_or_else(|| anyhow!("BinaryDataBlockStorageUseMode has no declared default"))?;
        model.set(
            cfg::F_BINARY_DATA_BLOCK_STORAGE_USE_MODE,
            IrValue::parse_text(value_kind, Some(default))?,
        );
    }
    let refs = |id: FieldId| -> Result<&[String]> {
        model
            .get(id)
            .and_then(IrValue::as_ref_list)
            .ok_or_else(|| anyhow!("missing {}", id.0))
    };
    let roles = refs(cfg::F_DEFAULT_ROLES)?;
    // Slot 12 mirrors the first UUID of the validated design-time list.
    let first = if roles.is_empty() {
        NIL_UUID
    } else {
        let slot = cfg::property_slot(cfg::F_DEFAULT_ROLES)
            .ok_or_else(|| anyhow!("missing default role slot"))?;
        item(t, slot)?
            .at(&[2, 2, 1])
            .and_then(Brace::as_atom)
            .ok_or_else(|| anyhow!("missing default role UUID"))?
    };
    expect(t, 12, &first.to_ascii_lowercase())?;
    let content = refs(cfg::F_CONTENT)?;
    // With both modes set to the exporting edition, 8.3.27, 8.5.1 and
    // 8.5.4 retain the links in the row but publish an empty Content,
    // even in a configuration without a standalone content file.
    let same_edition = shape == own_shape
        && compat_26 == platform.compatibility_packed()
        && compat_43 == compat_26;
    let content_refs = if same_edition || elevated_legacy {
        &[][..]
    } else {
        content
    };

    let property = |id: FieldId| -> Result<Element> {
        let name = schema
            .field(id)
            .ok_or_else(|| anyhow!("missing field {}", id.0))?
            .xml
            .tag;
        let value = model
            .get(id)
            .ok_or_else(|| anyhow!("missing Configuration {name}"))?;
        match value {
            IrValue::Ref(value)
                if crate::metadata_model::types::is_uuid(value)
                    && context.names.absent_object(value) != Some(true) =>
            {
                bail!("Configuration {name} requires a resolved object name, got {value}");
            }
            IrValue::Bool(flag) => Ok(leaf(name, if *flag { "true" } else { "false" })),
            IrValue::Localized(pairs) => {
                Ok(el(name).children(pairs.iter().map(|(language, text)| {
                    el("v8:item")
                        .child(leaf("v8:lang", language))
                        .child(leaf("v8:content", text))
                })))
            }
            _ => Ok(leaf(
                name,
                value
                    .as_str()
                    .ok_or_else(|| anyhow!("expected scalar Configuration {name}"))?,
            )),
        }
    };

    let mut p = el("Properties");
    let mut push = |element: Element| p.children.push(element);
    push(leaf("Name", head.name.clone()));
    push(localized_element("Synonym", &head.synonym)?);
    push(leaf("Comment", xml_text(&head.comment)));
    push(property(cfg::F_NAME_PREFIX)?);
    push(leaf(
        "ConfigurationExtensionCompatibilityMode",
        extension_compatibility,
    ));
    super::validate_stored_controls(&model)?;
    push(property(cfg::F_DEFAULT_RUN_MODE)?);
    let Some(IrValue::EnumList(purposes)) = model.get(cfg::F_USE_PURPOSES) else {
        bail!("missing Configuration UsePurposes");
    };
    push(
        el("UsePurposes").children(
            purposes
                .iter()
                .map(|name| leaf("v8:Value", name).attr("type", "app:ApplicationUsePurpose")),
        ),
    );
    push(property(cfg::F_SCRIPT_VARIANT)?);
    push(
        el("DefaultRoles").children(
            roles
                .iter()
                .map(|role| leaf("xr:Item", role).attr("type", "xr:MDObjectRef")),
        ),
    );
    for id in [
        cfg::F_VENDOR,
        cfg::F_VERSION,
        cfg::F_UPDATE_CATALOG_ADDRESS,
        cfg::F_INCLUDE_HELP_IN_CONTENTS,
        cfg::F_USE_MANAGED_IN_ORDINARY,
        cfg::F_USE_ORDINARY_IN_MANAGED,
    ] {
        push(property(id)?);
    }
    push(
        el(cfg::F_ADDITIONAL_DICTIONARIES.0).children(
            refs(cfg::F_ADDITIONAL_DICTIONARIES)?
                .iter()
                .map(|name| leaf("xr:Item", name).attr("type", "xr:MDObjectRef")),
        ),
    );
    push(property(cfg::F_COMMON_SETTINGS_STORAGE)?);
    push(property(cfg::F_REPORTS_USER_SETTINGS_STORAGE)?);
    push(property(cfg::F_REPORTS_VARIANTS_STORAGE)?);
    push(property(cfg::F_FORM_DATA_SETTINGS_STORAGE)?);
    push(property(cfg::F_DYNAMIC_LISTS_STORAGE)?);
    push(property(cfg::F_URL_STORAGE)?);
    push(
        el("Content").children(
            content_refs
                .iter()
                .map(|item| leaf("xr:Item", item).attr("type", "xr:MDObjectRef")),
        ),
    );
    push(property(cfg::F_DEFAULT_REPORT_FORM)?);
    push(property(cfg::F_DEFAULT_REPORT_VARIANT_FORM)?);
    push(property(cfg::F_DEFAULT_REPORT_SETTINGS_FORM)?);
    let template = property(cfg::F_APPEARANCE_TEMPLATE)?;
    super::validate_appearance_template(&template.text)?;
    push(template);
    push(property(cfg::F_DYNAMIC_LIST_FORM)?);
    // Field 37, written by `root.rs` (Управление задачами names
    // `CommonForm.ФормаПоиска` there).
    push(property(cfg::F_DEFAULT_SEARCH_FORM)?);
    for id in [
        cfg::F_HISTORY_FORM,
        cfg::F_VERSION_FORM,
        cfg::F_DIFFERENCES_FORM,
        cfg::F_USERS_CHOICE_FORM,
    ] {
        push(property(id)?);
    }
    for id in cfg::AUXILIARY_FORMS {
        if xml_2_21 {
            if shape == ConfigurationShape::V76 {
                push(property(id)?);
            } else {
                push(el(id.0));
            }
        } else if model
            .get(id)
            .and_then(IrValue::as_str)
            .is_some_and(|s| !s.is_empty())
        {
            bail!("Configuration.{} cannot be projected to XML 2.20", id.0);
        }
    }
    push(el("RequiredMobileApplicationPermissions"));
    push(functionalities);
    push(
        el(cfg::F_RESTRICTION_ROLES.0).children(
            refs(cfg::F_RESTRICTION_ROLES)?
                .iter()
                .map(|role| leaf("xr:Item", role).attr("type", "xr:MDObjectRef")),
        ),
    );
    push(
        mobile_urls(item(t, cfg::MOBILE_URLS_SLOT)?)
            .context("Configuration.MobileApplicationURLs")?,
    );
    push(share_types);
    // A tuple older than 8.5 read by 8.5 gets the defaults 8.5 gives such a
    // configuration (ERP УХ); the 8.5 tuple stores either БСП's set or those
    // same defaults (`v76_window_migration`), checked above.
    let pair = if shape == ConfigurationShape::V76 {
        v76_window_migration(t)?
    } else {
        cfg::WindowMigration::DIALOGS
    };
    if xml_2_21 {
        if shape == ConfigurationShape::V76 {
            push(property(cfg::F_WINDOW_INTERFACE)?);
            push(property(cfg::F_THEME)?);
        } else {
            use ibcmd_schema::configuration_v85_projection as v85;
            push(leaf(cfg::F_WINDOW_INTERFACE.0, v85::INTERFACE_VARIANT));
            push(leaf(cfg::F_THEME.0, v85::THEME));
        }
    } else if shape == ConfigurationShape::V76 {
        for id in [cfg::F_WINDOW_INTERFACE, cfg::F_THEME] {
            if model.get(id).and_then(IrValue::as_str)
                != schema.field(id).and_then(|field| field.xml.default_xml)
            {
                bail!("Configuration.{} cannot be projected to XML 2.20", id.0);
            }
        }
    }
    push(property(cfg::F_WINDOW_MODE)?);
    if xml_2_21 {
        push(leaf(cfg::F_WINDOWS_OPEN_VARIANT.0, pair.window));
    }
    push(property(cfg::F_DEFAULT_INTERFACE)?);
    if xml_2_21 {
        if shape == ConfigurationShape::V76 {
            push(property(cfg::F_CAPTION)?);
            push(property(cfg::F_SHORT_CAPTION)?);
        } else {
            push(el("Caption"));
            push(el("ShortCaption"));
        }
    }
    push(property(cfg::F_DEFAULT_STYLE)?);
    push(property(cfg::F_DEFAULT_LANGUAGE)?);
    for id in [
        cfg::F_BRIEF_INFORMATION,
        cfg::F_DETAILED_INFORMATION,
        cfg::F_COPYRIGHT,
        cfg::F_VENDOR_INFO_ADDRESS,
        cfg::F_CONFIG_INFO_ADDRESS,
        cfg::F_DATA_LOCK_CONTROL_MODE,
    ] {
        push(property(id)?);
    }
    for id in [
        cfg::F_BINARY_DATA_STORAGE_MODE,
        cfg::F_BINARY_DATA_BLOCK_STORAGE_USE_MODE,
    ] {
        let spec = schema
            .field(id)
            .ok_or_else(|| anyhow!("missing field {}", id.0))?;
        let value = model
            .get(id)
            .ok_or_else(|| anyhow!("missing Configuration {}", spec.xml.tag))?;
        if value.as_str() != spec.xml.default_xml {
            push(property(id)?);
        }
    }
    for id in [
        cfg::F_OBJECT_AUTONUMERATION_MODE,
        cfg::F_MODALITY_USE_MODE,
        cfg::F_SYNC_CALL_USE_MODE,
    ] {
        push(property(id)?);
    }
    push(property(cfg::F_INTERFACE_COMPAT_MODE)?);
    if xml_2_21 {
        push(leaf(cfg::F_INTERFACE_MIGRATION.0, pair.migration));
    }
    push(leaf("DatabaseTablespacesUseMode", "DontUse"));
    if platform.xml_format() == ibcmd_platform::XmlFormat::V2_22
        && t.len() == ConfigurationRecordLayout::V79_MEMBERS
        && let Some(mode) =
            ibcmd_ir::v79_tail::parse_v79_tail(&t[ConfigurationRecordLayout::V79_TAIL_START..])?
                .dynamic_restructuring_xml()
    {
        push(leaf(cfg::F_DYNAMIC_DATA_RESTRUCTURING_USE_MODE.0, mode));
    }
    push(property(cfg::F_COMPATIBILITY_MODE)?);
    let constants_form = match &parsed.default_constants_form {
        Some(id) => context
            .names
            .name(id)
            .filter(|name| {
                name.split_once('.').is_some_and(|(kind, short)| {
                    kind == ibcmd_schema::metadata_kind::COMMON_FORM_KIND
                        && ibcmd_1c_text::is_source_path_segment(short)
                })
            })
            .ok_or_else(|| {
                anyhow!("Configuration.DefaultConstantsForm has no CommonForm for {id}")
            })?,
        None => "",
    };
    push(leaf("DefaultConstantsForm", constants_form));

    // The enum also covers modes outside the supported root layouts.
    // The V79 projection to XML 2.20 already proved the legacy 0/0 pair
    // above. Its target edition cannot write that pair itself.
    if !legacy_projection {
        super::validate_interface_edition(&p, &context.version, shape)?;
        super::validate_interface_layout(&p, shape, platform.xml_format())?;
    }

    let mut internal = el("InternalInfo");
    for (class_id, object_id) in &parsed.contained {
        internal.children.push(
            el("xr:ContainedObject")
                .child(leaf("xr:ClassId", *class_id))
                .child(leaf("xr:ObjectId", object_id.clone())),
        );
    }
    let children = child_objects(parsed, context)?;
    Ok(el("Configuration")
        .attr("uuid", &parsed.uuid)
        .child(internal)
        .child(p)
        .child(children))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::super::brace::{Brace, parse_row};
    use super::super::super::export::{ExportContext, NameIndex, export_descriptor, object_names};
    use super::super::super::objects::parts::compatibility;
    use super::super::super::{DescriptorContext, compile_descriptor};
    use super::super::{FUNCTIONALITIES, SECTIONS};
    use super::{
        ConfigurationShape, configuration_service_facts, replace_child_roster, stored_shape,
        top_level_objects,
    };

    const NAMESPACES: &str = r#"xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#;

    fn file(lines: &[String]) -> String {
        let mut text = format!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<MetaDataObject {NAMESPACES} version=\"2.20\">\r\n"
        );
        for line in lines {
            text.push_str(line);
            text.push_str("\r\n");
        }
        text.push_str("</MetaDataObject>");
        text
    }

    #[test]
    fn window_theme_and_navigation_keep_their_independent_codes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty-xml-8.5.1");
        let path = root.join("Configuration.xml");
        let writer = DescriptorContext::new(&root, "2.21").unwrap();
        let reader = ExportContext {
            names: NameIndex::from_config_index(&writer.index),
            version: "2.21".into(),
            compat: compatibility(&writer),
        };
        let original = fs::read_to_string(&path).unwrap();
        for (theme, code) in [("Light", "1"), ("Dark", "2")] {
            let xml = original
                .replace(">NavigationLeft<", ">NavigationTop<")
                .replace(
                    "<ClientApplicationTheme>Auto",
                    &format!("<ClientApplicationTheme>{theme}"),
                );
            let bytes =
                compile_descriptor("Configuration", &path, xml.as_bytes(), &writer).unwrap();
            let tree = parse_row(&bytes).unwrap();
            let tuple = super::read_row(&tree).unwrap().tuple;
            assert_eq!(tuple[63].as_atom(), Some(code));
            assert_eq!(tuple[66].as_atom(), Some("1"));
            let exported = export_descriptor("Configuration", &bytes, &reader).unwrap();
            assert!(exported.contains(&format!(">{theme}</ClientApplicationTheme>")));
            assert!(
                exported.contains(">NavigationTop</MainClientApplicationWindowInterfaceVariant>")
            );
            let (_, mut prepared) = super::PreparedConfiguration::prepare(&tree).unwrap();
            prepared.0.tuple[63] = Brace::num(9);
            let error = prepared.render(&reader).unwrap_err();
            assert!(format!("{error:#}").contains("Configuration.ClientApplicationTheme"));
        }
    }

    /// A configuration goes XML -> row -> XML and comes back byte for byte,
    /// and its row lists the objects it names.
    #[test]
    fn a_configuration_round_trips_through_its_row() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-export-configuration-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir_all(root.join("Languages")).unwrap();
        let language_uuid = "22222222-2222-2222-2222-222222222222";
        fs::write(
            root.join("Languages").join("Русский.xml"),
            file(&[
                format!("\t<Language uuid=\"{language_uuid}\">"),
                "\t\t<Properties>".into(),
                "\t\t\t<Name>Русский</Name>".into(),
                "\t\t\t<Synonym/>".into(),
                "\t\t\t<Comment/>".into(),
                "\t\t\t<LanguageCode>ru</LanguageCode>".into(),
                "\t\t</Properties>".into(),
                "\t</Language>".into(),
            ]),
        )
        .unwrap();

        let mut lines = vec![
            "\t<Configuration uuid=\"11111111-1111-1111-1111-111111111111\">".to_string(),
            "\t\t<InternalInfo>".into(),
        ];
        for (index, section) in SECTIONS.iter().enumerate() {
            lines.push("\t\t\t<xr:ContainedObject>".into());
            lines.push(format!(
                "\t\t\t\t<xr:ClassId>{}</xr:ClassId>",
                section.class_id
            ));
            lines.push(format!(
                "\t\t\t\t<xr:ObjectId>00000000-0000-0000-0000-00000000000{}</xr:ObjectId>",
                index + 2
            ));
            lines.push("\t\t\t</xr:ContainedObject>".into());
        }
        lines.push("\t\t</InternalInfo>".into());
        for line in [
            "<Properties>",
            "\t<Name>C</Name>",
            "\t<Synonym>",
            "\t\t<v8:item>",
            "\t\t\t<v8:lang>ru</v8:lang>",
            "\t\t\t<v8:content>Конфигурация \"C\"</v8:content>",
            "\t\t</v8:item>",
            "\t</Synonym>",
            "\t<Comment/>",
            "\t<NamePrefix/>",
            "\t<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>",
            "\t<DefaultRunMode>ManagedApplication</DefaultRunMode>",
            "\t<UsePurposes>",
            "\t\t<v8:Value xsi:type=\"app:ApplicationUsePurpose\">PlatformApplication</v8:Value>",
            "\t</UsePurposes>",
            "\t<ScriptVariant>Russian</ScriptVariant>",
            "\t<DefaultRoles/>",
            "\t<Vendor>Фирма</Vendor>",
            "\t<Version>1.0.0.1</Version>",
            "\t<UpdateCatalogAddress/>",
            "\t<IncludeHelpInContents>true</IncludeHelpInContents>",
            "\t<UseManagedFormInOrdinaryApplication>true</UseManagedFormInOrdinaryApplication>",
            "\t<UseOrdinaryFormInManagedApplication>false</UseOrdinaryFormInManagedApplication>",
            "\t<AdditionalFullTextSearchDictionaries/>",
            "\t<CommonSettingsStorage/>",
            "\t<ReportsUserSettingsStorage/>",
            "\t<ReportsVariantsStorage/>",
            "\t<FormDataSettingsStorage/>",
            "\t<DynamicListsUserSettingsStorage/>",
            "\t<URLExternalDataStorage/>",
            "\t<Content/>",
            "\t<DefaultReportForm/>",
            "\t<DefaultReportVariantForm/>",
            "\t<DefaultReportSettingsForm/>",
            "\t<DefaultReportAppearanceTemplate/>",
            "\t<DefaultDynamicListSettingsForm/>",
            "\t<DefaultSearchForm/>",
            "\t<DefaultDataHistoryChangeHistoryForm/>",
            "\t<DefaultDataHistoryVersionDataForm/>",
            "\t<DefaultDataHistoryVersionDifferencesForm/>",
            "\t<DefaultCollaborationSystemUsersChoiceForm/>",
            "\t<RequiredMobileApplicationPermissions/>",
            "\t<UsedMobileApplicationFunctionalities>",
        ] {
            lines.push(format!("\t\t{line}"));
        }
        for (id, name) in FUNCTIONALITIES {
            let used = matches!(id, 0 | 18 | 25);
            lines.push("\t\t\t\t<app:functionality>".into());
            lines.push(format!(
                "\t\t\t\t\t<app:functionality>{name}</app:functionality>"
            ));
            lines.push(format!("\t\t\t\t\t<app:use>{used}</app:use>"));
            lines.push("\t\t\t\t</app:functionality>".into());
        }
        for line in [
            "\t</UsedMobileApplicationFunctionalities>",
            "\t<StandaloneConfigurationRestrictionRoles/>",
            "\t<MobileApplicationURLs/>",
            "\t<AllowedIncomingShareRequestTypes/>",
            "\t<MainClientApplicationWindowMode>Normal</MainClientApplicationWindowMode>",
            "\t<DefaultInterface/>",
            "\t<DefaultStyle/>",
            "\t<DefaultLanguage>Language.Русский</DefaultLanguage>",
            "\t<BriefInformation/>",
            "\t<DetailedInformation/>",
            "\t<Copyright/>",
            "\t<VendorInformationAddress/>",
            "\t<ConfigurationInformationAddress/>",
            "\t<DataLockControlMode>Managed</DataLockControlMode>",
            "\t<ObjectAutonumerationMode>NotAutoFree</ObjectAutonumerationMode>",
            "\t<ModalityUseMode>UseWithWarnings</ModalityUseMode>",
            "\t<SynchronousPlatformExtensionAndAddInCallUseMode>Use</SynchronousPlatformExtensionAndAddInCallUseMode>",
            "\t<InterfaceCompatibilityMode>TaxiEnableVersion8_2</InterfaceCompatibilityMode>",
            "\t<DatabaseTablespacesUseMode>DontUse</DatabaseTablespacesUseMode>",
            "\t<CompatibilityMode>Version8_3_27</CompatibilityMode>",
            "\t<DefaultConstantsForm/>",
            "</Properties>",
            "<ChildObjects>",
            "\t<Language>Русский</Language>",
            "</ChildObjects>",
        ] {
            lines.push(format!("\t\t{line}"));
        }
        lines.push("\t</Configuration>".into());
        let xml = file(&lines);
        let path = root.join("Configuration.xml");
        fs::write(&path, &xml).unwrap();

        let descriptor_context = DescriptorContext::new(&root, "2.20").unwrap();
        let row = compile_descriptor("Configuration", &path, xml.as_bytes(), &descriptor_context)
            .unwrap();
        let context = ExportContext {
            names: NameIndex::from_config_index(&descriptor_context.index),
            version: "2.20".to_string(),
            compat: compatibility(&descriptor_context),
        };
        assert_eq!(
            export_descriptor("Configuration", &row, &context).unwrap(),
            xml
        );
        // The base configuration in the native samples also stores Auto.
        let auto = xml.replace(">ManagedApplication<", ">Auto<");
        let compiled =
            compile_descriptor("Configuration", &path, auto.as_bytes(), &descriptor_context)
                .unwrap();
        let parsed = parse_row(&compiled).unwrap();
        let tuple = super::read_row(&parsed).unwrap().tuple;
        assert_eq!(tuple[21].as_atom(), Some("2"));
        assert_eq!(
            export_descriptor("Configuration", &compiled, &context).unwrap(),
            auto
        );
        for (mode, code) in [
            ("Workplace", "1"),
            ("FullscreenWorkplace", "2"),
            ("Kiosk", "3"),
            ("EmbeddedWorkplace", "4"),
        ] {
            let input = xml.replace(">Normal<", &format!(">{mode}<"));
            let bytes = compile_descriptor(
                "Configuration",
                &path,
                input.as_bytes(),
                &descriptor_context,
            )
            .unwrap();
            let parsed = parse_row(&bytes).unwrap();
            assert_eq!(
                super::read_row(&parsed).unwrap().tuple[45].as_atom(),
                Some(code)
            );
            assert_eq!(
                export_descriptor("Configuration", &bytes, &context).unwrap(),
                input
            );
        }
        for (name, code, service) in [("Version8_2_13", "2", 2), ("Version8_2_16", "0", 80214)] {
            let input = xml.replace(
                "<CompatibilityMode>Version8_3_27",
                &format!("<CompatibilityMode>{name}"),
            );
            let bytes = compile_descriptor(
                "Configuration",
                &path,
                input.as_bytes(),
                &descriptor_context,
            )
            .unwrap();
            let tree = parse_row(&bytes).unwrap();
            assert_eq!(
                super::read_row(&tree).unwrap().tuple[26].as_atom(),
                Some(code)
            );
            assert_eq!(
                configuration_service_facts(&tree).unwrap().compatibility,
                service
            );
            assert!(super::fold_split_compatibility(&tree).is_none());
            assert_eq!(
                export_descriptor("Configuration", &bytes, &context).unwrap(),
                input
            );
        }
        // The row a native import stages: the compatibility in field 26 is the
        // configuration's own (8.3.24), the extension compatibility in field 43
        // is the platform's edition.
        let text = String::from_utf8(row.clone()).unwrap();
        let staged = text.replacen("80327", "80324", 1);
        assert_ne!(staged, text);
        let exported = export_descriptor("Configuration", staged.as_bytes(), &context).unwrap();
        assert!(exported.contains("<CompatibilityMode>Version8_3_24</CompatibilityMode>"));
        assert!(exported.contains(
            "<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>"
        ));
        assert_eq!(exported.replace("Version8_3_24", "Version8_3_27"), xml);
        // The V68 row in corpus-group-behavior-combinations retains the
        // extension mode of the 8.5 writer. The 8.3 reader still prints its
        // own edition. Changing the configuration mode is not equivalent.
        let (prefix, suffix) = text.rsplit_once("80327").unwrap();
        let retained = format!("{prefix}80501{suffix}");
        assert_eq!(
            export_descriptor("Configuration", retained.as_bytes(), &context).unwrap(),
            xml
        );
        for invalid in [
            format!("{prefix}80502{suffix}"),
            text.replacen("80327", "80501", 1),
        ] {
            assert!(export_descriptor("Configuration", invalid.as_bytes(), &context).is_err());
        }
        // A shortened V66 tuple is promoted only for reading its defaults.
        // It cannot use the physical V68 exception for a newer writer.
        let mut old = parse_row(&row).unwrap();
        let index = SECTIONS
            .iter()
            .position(|section| matches!(section.wrapper, super::Wrapper::Properties))
            .unwrap();
        let tuple = old.as_list_mut().unwrap()[3 + index].as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        tuple.truncate(59);
        tuple[0] = Brace::num(66);
        let index = ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout::FUNCTIONALITY_TABLE_SLOT;
        let used = std::collections::BTreeSet::from([0, 25]);
        let permissions = super::super::permissions_of(&used);
        let legacy_permissions = super::super::legacy_permissions_of(&used);
        tuple[40] = super::super::permission_table(
            &permissions,
            used.contains(&40),
            &std::collections::BTreeMap::new(),
        );
        tuple[51] =
            super::super::permission_flags(&legacy_permissions, &std::collections::BTreeMap::new());
        tuple[index] = super::super::functionality_table(&used, ConfigurationShape::V68, &[]);
        let functions = tuple[index].as_list_mut().unwrap();
        functions.truncate(35);
        functions[0] = Brace::num(1);
        functions[1] = Brace::num(33);
        functions.push(Brace::num(0));
        let old_bytes = crate::metadata_model::brace::serialize_row(&old);
        let older_xml = export_descriptor("Configuration", &old_bytes, &context).unwrap();
        assert!(older_xml.contains("<CompatibilityMode>Version8_3_27</CompatibilityMode>"));
        let old_text = String::from_utf8(old_bytes).unwrap();
        let (before, after) = old_text.rsplit_once("80327").unwrap();
        let bad = format!("{before}80501{after}");
        let error = export_descriptor("Configuration", bad.as_bytes(), &context).unwrap_err();
        assert!(format!("{error:#}").contains("newer than"), "{error:#}");
        // A non-staged V68 row storing an older compatibility in both fields 26
        // and 43 still prints the reading platform's edition for
        // ConfigurationExtensionCompatibilityMode (matching native 8.3.27.2214).
        let older_v68 = text.replace("80327", "80321");
        assert_ne!(older_v68, text);
        let exported_older =
            export_descriptor("Configuration", older_v68.as_bytes(), &context).unwrap();
        assert!(exported_older.contains("<CompatibilityMode>Version8_3_21</CompatibilityMode>"));
        assert!(exported_older.contains(
            "<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>"
        ));
        // Legacy `Version8_1` stores `1` in field 26 while field 43 keeps the
        // platform's extension compatibility mode.
        let staged_v81 = text.replacen("80327", "1", 1);
        assert_ne!(staged_v81, text);
        let exported_v81 =
            export_descriptor("Configuration", staged_v81.as_bytes(), &context).unwrap();
        assert!(exported_v81.contains("<CompatibilityMode>Version8_1</CompatibilityMode>"));
        assert!(exported_v81.contains(
            "<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>"
        ));
        let service_v81 =
            configuration_service_facts(&parse_row(staged_v81.as_bytes()).unwrap()).unwrap();
        assert_eq!(service_v81.compatibility, 1);
        let tree = parse_row(&row).unwrap();
        let service = configuration_service_facts(&tree).unwrap();
        assert_eq!(service.uuid, "11111111-1111-1111-1111-111111111111");
        assert_eq!(service.name, "C");
        assert!(service.include_help_in_contents);
        assert_eq!(service.compatibility, 80327);
        assert_eq!(
            service.children,
            [("Language".into(), vec![language_uuid.into()])]
        );
        assert_eq!(
            service.synonym,
            Brace::List(vec![
                Brace::num(1),
                Brace::str("ru"),
                Brace::str("Конфигурация \"C\""),
            ])
        );
        assert!(configuration_service_facts(&Brace::List(vec![])).is_err());
        let names = object_names("Configuration", &tree).unwrap();
        assert_eq!(names.uuid, "11111111-1111-1111-1111-111111111111");
        assert_eq!(names.full_name, "Configuration");
        assert_eq!(
            top_level_objects(&tree).unwrap(),
            vec![("Language".to_string(), language_uuid.to_string())]
        );

        // Simulate removing the language from a CF-loaded configuration. Its
        // extension compatibility and opaque footer belong to the stored row.
        let staged = staged.replace("{0,\"\",\"\"}", "{1,\"\",\"\"},\r\n{42}");
        let removed = xml.replace("<Language>Русский</Language>", "").replace(
            "<CompatibilityMode>Version8_3_27",
            "<CompatibilityMode>Version8_3_24",
        );
        let compiled = compile_descriptor(
            "Configuration",
            &path,
            removed.as_bytes(),
            &descriptor_context,
        )
        .unwrap();
        let grafted = replace_child_roster(staged.as_bytes(), &compiled).unwrap();
        let expected = staged.replace(&format!(",1,{language_uuid}}}"), ",0}");
        assert_ne!(expected, staged);
        assert_eq!(grafted, expected.as_bytes());

        // Lock and numbering modes round-trip. Native XML leaves Content
        // empty even when the descriptor stores a language reference.
        for (lock_mode, autonum, content) in [
            (
                "Automatic",
                "AutoFree",
                "\t\t\t<Content>\r\n\t\t\t\t<xr:Item xsi:type=\"xr:MDObjectRef\">Language.Русский</xr:Item>\r\n\t\t\t</Content>",
            ),
            ("AutomaticAndManaged", "NotAutoFree", "\t\t\t<Content/>"),
        ] {
            let variant = xml
                .replace(
                    "<DataLockControlMode>Managed</DataLockControlMode>",
                    &format!("<DataLockControlMode>{lock_mode}</DataLockControlMode>"),
                )
                .replace(
                    "<ObjectAutonumerationMode>NotAutoFree</ObjectAutonumerationMode>",
                    &format!("<ObjectAutonumerationMode>{autonum}</ObjectAutonumerationMode>"),
                )
                .replace("\t\t\t<Content/>", content);
            assert_ne!(variant, xml);
            let compiled = compile_descriptor(
                "Configuration",
                &path,
                variant.as_bytes(),
                &descriptor_context,
            )
            .unwrap();
            let tree = parse_row(&compiled).unwrap();
            let slot = super::cfg::property_slot(super::cfg::F_CONTENT).unwrap();
            let links = &super::read_row(&tree).unwrap().tuple[slot];
            assert_eq!(
                super::serialize(links).contains(language_uuid),
                content.contains("Language.")
            );
            assert_eq!(
                export_descriptor("Configuration", &compiled, &context).unwrap(),
                variant.replace(content, "\t\t\t<Content/>")
            );
        }

        // Six-section historical roots are accepted for export only; the
        // seventh contained object id is derived and non-export readers keep
        // rejecting the shorter row.
        let mut six = parse_row(&row).unwrap();
        let members = six.as_list_mut().unwrap();
        members.remove(3 + SECTIONS.len() - 1);
        members[2] = Brace::num((SECTIONS.len() - 1) as i64);
        let six_bytes = crate::metadata_model::brace::serialize_row(&six);
        let six_row = parse_row(&six_bytes).unwrap();
        assert!(stored_shape(&six_row).is_err());
        assert!(top_level_objects(&six_row).is_err());
        let exported = export_descriptor("Configuration", &six_bytes, &context).unwrap();
        let derived = super::super::derived_contained_object_id(
            "11111111-1111-1111-1111-111111111111",
            SECTIONS[SECTIONS.len() - 1].class_id,
        );
        assert!(
            exported.contains(&format!("<xr:ObjectId>{derived}</xr:ObjectId>")),
            "{exported}"
        );

        // Non-default binary-data storage modes are decoded from their typed
        // slots and printed in canonical XML order.
        let mut storage_row = parse_row(&row).unwrap();
        let index = SECTIONS
            .iter()
            .position(|section| matches!(section.wrapper, super::Wrapper::Properties))
            .unwrap();
        let tuple = storage_row.as_list_mut().unwrap()[3 + index]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        for (field, value) in [
            (
                ibcmd_format_schema::configuration::F_BINARY_DATA_STORAGE_MODE,
                Brace::num(1),
            ),
            (
                ibcmd_format_schema::configuration::F_BINARY_DATA_BLOCK_STORAGE_USE_MODE,
                Brace::num(0),
            ),
        ] {
            let slot = ibcmd_format_schema::configuration::property_slot(field).unwrap();
            tuple[slot] = value;
        }
        let storage_bytes = crate::metadata_model::brace::serialize_row(&storage_row);
        let storage_xml = export_descriptor("Configuration", &storage_bytes, &context).unwrap();
        assert!(
            storage_xml.contains("<BinaryDataStorageMode>Use</BinaryDataStorageMode>"),
            "{storage_xml}"
        );
        assert!(
            storage_xml
                .contains("<BinaryDataBlockStorageUseMode>Use</BinaryDataBlockStorageUseMode>"),
            "{storage_xml}"
        );
        let compiled_storage = compile_descriptor(
            "Configuration",
            &path,
            storage_xml.as_bytes(),
            &descriptor_context,
        )
        .unwrap();
        assert_eq!(parse_row(&compiled_storage).unwrap(), storage_row);

        // A row written by a pre-capability-table ibcmd-rs release keeps its
        // old closed permission map on export while new writes stay current.
        let mut legacy_row = parse_row(&row).unwrap();
        let index = SECTIONS
            .iter()
            .position(|section| matches!(section.wrapper, super::Wrapper::Properties))
            .unwrap();
        let tuple = legacy_row.as_list_mut().unwrap()[3 + index]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        let table = tuple[53].as_list_mut().unwrap();
        let location = FUNCTIONALITIES.iter().position(|(id, _)| *id == 1).unwrap();
        let pair = table[2 + location].as_list_mut().unwrap();
        pair[1] = Brace::num(1);
        let old_used = std::collections::BTreeSet::from([0, 1, 18, 25]);
        let old_permissions = super::super::legacy_writer_permissions_of(&old_used);
        tuple[40] = super::super::permission_table(
            &old_permissions,
            false,
            &std::collections::BTreeMap::new(),
        );
        tuple[51] = super::super::legacy_writer_permission_flags(
            &old_permissions,
            &std::collections::BTreeMap::new(),
        );
        let old_bytes = crate::metadata_model::brace::serialize_row(&legacy_row);
        let old_xml = export_descriptor("Configuration", &old_bytes, &context).unwrap();
        assert!(old_xml.contains(
            "<app:functionality>Location</app:functionality>\r\n\t\t\t\t\t<app:use>true</app:use>"
        ));
        let mut mixed = legacy_row;
        let mixed_tuple = mixed.as_list_mut().unwrap()[3 + index]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        mixed_tuple[51] = super::super::permission_flags(
            &super::super::legacy_permissions_of(&old_used),
            &std::collections::BTreeMap::new(),
        );
        let mixed_bytes = crate::metadata_model::brace::serialize_row(&mixed);
        assert!(export_descriptor("Configuration", &mixed_bytes, &context).is_err());
    }

    #[test]
    fn v67_1447_split_compatibility_projects_reader_edition() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty-xml-8.3.27");
        let path = root.join("Configuration.xml");
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let xml = fs::read_to_string(&path)
            .unwrap()
            .replace("Version8_3_27", "Version8_3_12");
        let bytes = compile_descriptor("Configuration", &path, xml.as_bytes(), &context).unwrap();
        let original = parse_row(&bytes).unwrap();
        assert_eq!(stored_shape(&original).unwrap(), ConfigurationShape::V67);
        let export = ExportContext {
            names: NameIndex::from_config_index(&context.index),
            version: "2.20".to_string(),
            compat: compatibility(&context),
        };
        let render = |row: &Brace| {
            let bytes = crate::metadata_model::brace::serialize_row(row);
            export_descriptor("Configuration", &bytes, &export)
        };
        let expected = render(&original).unwrap();
        let index = SECTIONS
            .iter()
            .position(|section| matches!(section.wrapper, super::Wrapper::Properties))
            .unwrap();
        assert!(expected.contains("<CompatibilityMode>Version8_3_12</CompatibilityMode>"));
        assert!(expected.contains("<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>"));
        for mode in [80310, 80311, 80328, 80501] {
            let mut row = original.clone();
            let tuple = row.as_list_mut().unwrap()[3 + index].as_list_mut().unwrap()[1]
                .as_list_mut()
                .unwrap()[1]
                .as_list_mut()
                .unwrap();
            tuple[43] = Brace::num(mode);
            if mode == 80310 {
                assert_eq!(render(&row).unwrap(), expected);
            } else {
                assert!(render(&row).is_err());
            }
        }
    }

    #[test]
    fn block_storage_uses_the_writer_root_even_in_lower_compatibility() {
        for (dir, dialect, tag, writer_mode) in [
            ("empty-xml-8.3.27", "2.20", "68", "80327"),
            ("empty-xml-8.5.1", "2.21", "76", "80501"),
        ] {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/file-infobase")
                .join(dir);
            let path = root.join("Configuration.xml");
            let writer = DescriptorContext::new(&root, dialect).unwrap();
            let original = fs::read_to_string(&path).unwrap();
            let xml = original.replace(
                "<CompatibilityMode>Version8_",
                "<BinaryDataBlockStorageUseMode>Use</BinaryDataBlockStorageUseMode><CompatibilityMode>Version8_",
            );
            let current = format!(
                "<CompatibilityMode>{}",
                super::version_text(writer_mode.parse().unwrap())
            );
            let xml = xml.replace(&current, "<CompatibilityMode>Version8_3_8");
            let bytes =
                compile_descriptor("Configuration", &path, xml.as_bytes(), &writer).unwrap();
            let tree = parse_row(&bytes).unwrap();
            let fields = super::read_row(&tree).unwrap().tuple;
            assert_eq!(fields[0].as_atom(), Some(tag));
            assert_eq!(fields[26].as_atom(), Some("80308"));
            assert_eq!(fields[43].as_atom(), Some(writer_mode));
            assert_eq!(fields[60].as_atom(), Some("0"));
        }
    }

    #[test]
    fn mobile_url_payload_keeps_platform_flags_and_checks_count() {
        let raw =
            r##"{1,{"#",75978d46-0060-4051-9c7e-ee13dd829d2b,{0,"https://example.org",0,1,0}}}"##;
        let row = parse_row(raw.as_bytes()).unwrap();
        let urls = super::mobile_urls(&row).unwrap();
        let value = urls.child("Value").unwrap();
        assert_eq!(value.child_text("useIOS"), Some("true"));
        assert_eq!(value.child_text("useAndroid"), Some("false"));
        assert_eq!(value.child_text("useWindows"), Some("false"));
        let mut props = super::el("Properties");
        props.children.push(urls);
        assert_eq!(super::super::mobile_urls(&props).unwrap(), row);
        for bad in [raw.replacen("{1,", "{2,", 1), raw.replace(",1,0}", ",3,0}")] {
            assert!(super::mobile_urls(&parse_row(bad.as_bytes()).unwrap()).is_err());
        }
    }

    #[test]
    fn root_references_keep_distinct_native_slots() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty-xml-8.5.1");
        let path = root.join("Configuration.xml");
        let mut writer = DescriptorContext::new(&root, "2.21").unwrap();
        let mut reader = ExportContext {
            names: NameIndex::from_config_index(&writer.index),
            version: "2.21".into(),
            compat: compatibility(&writer),
        };
        let mut xml = fs::read_to_string(&path).unwrap();
        let role = "20000000-0000-4000-8000-000000000052";
        writer
            .index
            .external_objects
            .insert("Role.Restricted".into(), role.into());
        reader.names.set_name(role, "Role.Restricted");
        xml = xml.replace("<StandaloneConfigurationRestrictionRoles/>",
            "<StandaloneConfigurationRestrictionRoles><xr:Item>Role.Restricted</xr:Item></StandaloneConfigurationRestrictionRoles>")
            .replace("<DefaultReportAppearanceTemplate/>",
                "<DefaultReportAppearanceTemplate>CommonTemplate.Print</DefaultReportAppearanceTemplate>");
        let mut expected = Vec::new();
        for (slot, tag, kind) in [
            (22usize, "CommonSettingsStorage", "SettingsStorage"),
            (23, "ReportsUserSettingsStorage", "SettingsStorage"),
            (24, "ReportsVariantsStorage", "SettingsStorage"),
            (25, "FormDataSettingsStorage", "SettingsStorage"),
            (30, "DefaultReportForm", "CommonForm"),
            (31, "DefaultReportVariantForm", "CommonForm"),
            (32, "DefaultReportSettingsForm", "CommonForm"),
            (37, "DefaultSearchForm", "CommonForm"),
            (34, "DynamicListsUserSettingsStorage", "SettingsStorage"),
            (55, "URLExternalDataStorage", "SettingsStorage"),
            (35, "DefaultDynamicListSettingsForm", "CommonForm"),
            (46, "DefaultDataHistoryChangeHistoryForm", "CommonForm"),
            (47, "DefaultDataHistoryVersionDataForm", "CommonForm"),
            (48, "DefaultDataHistoryVersionDifferencesForm", "CommonForm"),
            (
                50,
                "DefaultCollaborationSystemUsersChoiceForm",
                "CommonForm",
            ),
            (69, "AuxiliaryReportForm", "CommonForm"),
            (70, "AuxiliaryReportVariantForm", "CommonForm"),
            (71, "AuxiliaryReportSettingsForm", "CommonForm"),
            (72, "AuxiliaryDynamicListSettingsForm", "CommonForm"),
            (73, "AuxiliaryDataHistoryChangeHistoryForm", "CommonForm"),
            (74, "AuxiliaryDataHistoryVersionDataForm", "CommonForm"),
            (
                75,
                "AuxiliaryDataHistoryVersionDifferencesForm",
                "CommonForm",
            ),
            (
                76,
                "AuxiliaryCollaborationSystemUsersChoiceForm",
                "CommonForm",
            ),
        ] {
            let id = format!("20000000-0000-4000-8000-{slot:012}");
            let name = format!("{kind}.Target{slot}");
            writer
                .index
                .external_objects
                .insert(name.clone(), id.clone());
            reader.names.set_name(&id, &name);
            let element = format!("<{tag}>{name}</{tag}>");
            xml = xml.replace(&format!("<{tag}/>"), &element);
            expected.push((slot, id, element));
        }
        let bytes = compile_descriptor("Configuration", &path, xml.as_bytes(), &writer).unwrap();
        let tree = parse_row(&bytes).unwrap();
        let tuple = super::read_row(&tree).unwrap().tuple;
        let output = export_descriptor("Configuration", &bytes, &reader).unwrap();
        assert_eq!(
            tuple[52].at(&[2, 2, 1]).and_then(Brace::as_atom),
            Some(role)
        );
        assert_eq!(tuple[56].as_str(), Some("CommonTemplate.Print"));
        assert!(output.contains(">Role.Restricted</xr:Item>"));
        assert!(output.contains(">CommonTemplate.Print</DefaultReportAppearanceTemplate>"));
        for (slot, id, element) in expected {
            assert_eq!(tuple[slot].as_atom(), Some(id.as_str()));
            assert!(output.contains(&element), "{element}");
        }
    }

    #[test]
    fn directory_reference_is_the_default_constants_form() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty-xml-8.5.1");
        let path = root.join("Configuration.xml");
        let mut writer = DescriptorContext::new(&root, "2.21").unwrap();
        let id = "20000000-0000-4000-8000-000000000001";
        let name = "CommonForm.Options";
        writer.index.external_objects.insert(name.into(), id.into());
        let xml = fs::read_to_string(&path).unwrap().replace(
            "<DefaultConstantsForm/>",
            &format!("<DefaultConstantsForm>{name}</DefaultConstantsForm>"),
        );
        let bytes = compile_descriptor("Configuration", &path, xml.as_bytes(), &writer).unwrap();
        let tree = parse_row(&bytes).unwrap();
        let (_, prepared) = super::PreparedConfiguration::prepare(&tree).unwrap();
        assert_eq!(prepared.0.default_constants_form.as_deref(), Some(id));
        let mut reader = ExportContext {
            names: NameIndex::from_config_index(&writer.index),
            version: "2.21".into(),
            compat: compatibility(&writer),
        };
        reader.names.set_name(id, "Language.Options");
        let error = prepared.render(&reader).unwrap_err();
        assert!(error.to_string().contains("DefaultConstantsForm"));
        reader.names.set_name(id, name);
        assert!(
            prepared
                .render(&reader)
                .unwrap()
                .contains("<DefaultConstantsForm>CommonForm.Options</DefaultConstantsForm>")
        );
    }

    #[test]
    fn a_roster_edit_preserves_the_properties_and_footer_of_other_stored_shapes() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase");
        for (dir, dialect, shape) in [
            ("empty-xml-8.3.27", "2.20", ConfigurationShape::V67),
            ("empty-xml-8.5.1", "2.21", ConfigurationShape::V76),
        ] {
            let root = fixtures.join(dir);
            let path = root.join("Configuration.xml");
            let context = DescriptorContext::new(&root, dialect).unwrap();
            let xml = fs::read_to_string(&path).unwrap();
            let xml = if shape == ConfigurationShape::V67 {
                xml.replace("Version8_3_27", "Version8_3_24")
            } else {
                xml
            };
            let without_language = xml.replace("<Language>Русский</Language>", "");
            assert_ne!(without_language, xml);
            let compile = |xml: &str| {
                let bytes =
                    compile_descriptor("Configuration", &path, xml.as_bytes(), &context).unwrap();
                assert_eq!(stored_shape(&parse_row(&bytes).unwrap()).unwrap(), shape);
                bytes
            };
            let with_cf_footer = |bytes| {
                let text = String::from_utf8(bytes).unwrap();
                let text_with_footer = text.replace("{0,\"\",\"\"}", "{1,\"\",\"\"},\r\n{42}");
                assert_ne!(text_with_footer, text);
                text_with_footer.into_bytes()
            };
            let original = with_cf_footer(compile(&xml));
            let compiled = compile(&without_language);
            let grafted = replace_child_roster(&original, &compiled).unwrap();
            assert_eq!(grafted, with_cf_footer(compiled), "{shape:?}");
        }
    }

    #[test]
    fn disabled_permission_group_messages_keep_measured_legacy_tables() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase");
        let message = |name: &str, content: &str| {
            format!(
                "\t\t\t\t<app:permissionMessage>\n\t\t\t\t\t<app:permission>{name}</app:permission>\n\t\t\t\t\t<app:description>\n\t\t\t\t\t\t<v8:item>\n\t\t\t\t\t\t\t<v8:lang>ru</v8:lang>\n\t\t\t\t\t\t\t<v8:content>{content}</v8:content>\n\t\t\t\t\t\t</v8:item>\n\t\t\t\t\t</app:description>\n\t\t\t\t</app:permissionMessage>\n"
            )
        };
        let close = "\t\t\t</UsedMobileApplicationFunctionalities>";
        for (dir, dialect) in [("empty-xml-8.3.27", "2.20"), ("empty-xml-8.5.1", "2.21")] {
            let root = fixtures.join(dir);
            let path = root.join("Configuration.xml");
            let context = DescriptorContext::new(&root, dialect).unwrap();
            let original = fs::read_to_string(&path).unwrap();
            let cases = [
                (
                    "all groups",
                    vec![
                        ("PermissionGroupPhone", "msg Phone"),
                        ("PermissionGroupCallLog", "msg CallLog"),
                        ("PermissionGroupSMS", "msg SMS"),
                    ],
                    vec![13u32, 14, 15],
                ),
                (
                    "phone only",
                    vec![("PermissionGroupPhone", "msg Phone")],
                    vec![13],
                ),
                (
                    "SMS only",
                    vec![("PermissionGroupSMS", "msg SMS")],
                    vec![15],
                ),
            ];
            for (label, messages, expected_optional) in cases {
                let inserted = messages
                    .iter()
                    .map(|(name, content)| message(name, content))
                    .collect::<String>();
                let xml = original.replacen(close, &format!("{inserted}{close}"), 1);
                assert_ne!(xml, original, "{dir}/{label}");
                let bytes =
                    compile_descriptor("Configuration", &path, xml.as_bytes(), &context).unwrap();
                let row = parse_row(&bytes).unwrap();
                let index = SECTIONS
                    .iter()
                    .position(|section| matches!(section.wrapper, super::Wrapper::Properties))
                    .unwrap();
                let tuple = row.as_list().unwrap()[3 + index].as_list().unwrap()[1]
                    .as_list()
                    .unwrap()[1]
                    .as_list()
                    .unwrap();
                let p40 = tuple[40].as_list().unwrap();
                let mut keys = Vec::new();
                let mut enabled = Vec::new();
                for entry in &p40[1..] {
                    let pair = entry.as_list().unwrap();
                    let key = pair[0].as_list().unwrap();
                    let id = if key.len() == 1 {
                        None
                    } else {
                        Some(key[2].as_atom().unwrap().parse::<u32>().unwrap())
                    };
                    keys.push(id);
                    let value = pair[1].as_list().unwrap();
                    if value[1].as_atom() == Some("1")
                        && let Some(id) = id
                    {
                        enabled.push(id);
                    }
                }
                enabled.sort_unstable();
                assert_eq!(enabled, vec![28, 29], "{dir}/{label}: enabled field 40");
                let p51 = tuple[51].as_list().unwrap();
                let entries = p51[2..]
                    .iter()
                    .map(|entry| {
                        let fields = entry.as_list().unwrap();
                        (
                            fields[0].as_atom().unwrap().parse::<u32>().unwrap(),
                            fields[1].as_atom() == Some("1"),
                            fields[2].as_atom() == Some("1"),
                        )
                    })
                    .collect::<Vec<_>>();
                for id in [13u32, 14, 15] {
                    let expected = expected_optional.contains(&id);
                    assert_eq!(
                        keys.contains(&Some(id)),
                        expected,
                        "{dir}/{label}: field 40 key {id}"
                    );
                    assert!(
                        !enabled.contains(&id),
                        "{dir}/{label}: disabled field 40 value {id}"
                    );
                    let entry = entries.iter().find(|(candidate, _, _)| *candidate == id);
                    assert_eq!(entry.is_some(), expected, "{dir}/{label}: field 51 id {id}");
                    if let Some((_, flag, described)) = entry {
                        assert!(!flag, "{dir}/{label}: field 51 flag {id}");
                        assert!(described, "{dir}/{label}: field 51 described {id}");
                    }
                }
                let exported = export_descriptor(
                    "Configuration",
                    &bytes,
                    &ExportContext {
                        names: NameIndex::from_config_index(&context.index),
                        version: dialect.to_owned(),
                        compat: compatibility(&context),
                    },
                )
                .unwrap();
                for (name, _) in &messages {
                    assert!(
                        exported.contains(&format!("<app:permission>{name}</app:permission>")),
                        "{dir}/{label}: re-export {name}"
                    );
                }
            }
        }
    }

    #[test]
    fn v67_1448_mobile_table_variants_preserve_permissions() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty-xml-8.3.27");
        let path = root.join("Configuration.xml");
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let xml = fs::read_to_string(&path)
            .unwrap()
            .replace("Version8_3_27", "Version8_3_12");
        let bytes = compile_descriptor("Configuration", &path, xml.as_bytes(), &context).unwrap();
        let original = parse_row(&bytes).unwrap();
        assert_eq!(stored_shape(&original).unwrap(), ConfigurationShape::V67);
        let export = ExportContext {
            names: NameIndex::from_config_index(&context.index),
            version: "2.20".to_string(),
            compat: compatibility(&context),
        };
        let render = |row: &Brace| {
            let bytes = crate::metadata_model::brace::serialize_row(row);
            export_descriptor("Configuration", &bytes, &export)
        };
        let expected = render(&original).unwrap();
        let index = SECTIONS
            .iter()
            .position(|section| matches!(section.wrapper, super::Wrapper::Properties))
            .unwrap();
        for (explicit, omit_undefined) in [(false, true), (true, false), (true, true)] {
            let mut row = original.clone();
            let tuple = row.as_list_mut().unwrap()[3 + index].as_list_mut().unwrap()[1]
                .as_list_mut()
                .unwrap()[1]
                .as_list_mut()
                .unwrap();
            if explicit {
                let flags = tuple[53].as_list_mut().unwrap();
                assert_eq!(flags[1], Brace::num(37));
                flags[1] = Brace::num(38);
                flags.insert(
                    flags.len() - 1,
                    Brace::List(vec![Brace::num(41), Brace::num(0)]),
                );
            }
            if omit_undefined {
                let map = tuple[40].as_list_mut().unwrap();
                assert_eq!(map[0], Brace::num(28));
                map[0] = Brace::num(27);
                let undefined = map.remove(2);
                assert_eq!(undefined.at(&[0, 0]), Some(&Brace::str("U")));
            }
            assert_eq!(render(&row).unwrap(), expected);
            if omit_undefined {
                let mut wrong_flag = row.clone();
                let map = wrong_flag.as_list_mut().unwrap()[3 + index]
                    .as_list_mut()
                    .unwrap()[1]
                    .as_list_mut()
                    .unwrap()[1]
                    .as_list_mut()
                    .unwrap()[40]
                    .as_list_mut()
                    .unwrap();
                let value = &mut map[1].as_list_mut().unwrap()[1].as_list_mut().unwrap()[1];
                *value = Brace::flag(*value == Brace::num(0));
                assert!(render(&wrong_flag).is_err());
            }
            let mut opaque = row.clone();
            let flags = opaque.as_list_mut().unwrap()[3 + index]
                .as_list_mut()
                .unwrap()[1]
                .as_list_mut()
                .unwrap()[1]
                .as_list_mut()
                .unwrap()[53]
                .as_list_mut()
                .unwrap();
            let last_pair = flags.len() - 2;
            flags[last_pair]
                .as_list_mut()
                .unwrap()
                .push(Brace::List(vec![Brace::num(99)]));
            assert!(render(&opaque).is_err());
            if explicit {
                let mut conflict = row.clone();
                let flags = conflict.as_list_mut().unwrap()[3 + index]
                    .as_list_mut()
                    .unwrap()[1]
                    .as_list_mut()
                    .unwrap()[1]
                    .as_list_mut()
                    .unwrap()[53]
                    .as_list_mut()
                    .unwrap();
                *flags.last_mut().unwrap() = Brace::num(1);
                assert!(render(&conflict).is_err());
            }
            let mut invalid = row.clone();
            let map = invalid.as_list_mut().unwrap()[3 + index]
                .as_list_mut()
                .unwrap()[1]
                .as_list_mut()
                .unwrap()[1]
                .as_list_mut()
                .unwrap()[40]
                .as_list_mut()
                .unwrap();
            map[1] = map[3].clone();
            assert!(render(&invalid).is_err());
        }
    }

    fn v79_source() -> (crate::test_scratch::TestScratch, String) {
        let root = std::env::temp_dir().join(format!("ibcmd-root-v79-{}", uuid::Uuid::new_v4()));
        let scratch = crate::test_scratch::TestScratch::adopt(&root);
        let root = root.as_path();
        let template = include_str!(
            "../../../../crates/ibcmd-dump/src/mssql_dump/empty_configuration/Configuration_8_5_4.xml"
        );
        let cfg_use = template
            .replace("@CONFIGURATION@", "10000000-0000-4000-8000-000000000010")
            .replace("@OBJECT1@", "10000000-0000-4000-8000-000000000001")
            .replace("@OBJECT2@", "10000000-0000-4000-8000-000000000002")
            .replace("@OBJECT3@", "10000000-0000-4000-8000-000000000003")
            .replace("@OBJECT4@", "10000000-0000-4000-8000-000000000004")
            .replace("@OBJECT5@", "10000000-0000-4000-8000-000000000005")
            .replace("@OBJECT6@", "10000000-0000-4000-8000-000000000006")
            .replace("@OBJECT7@", "10000000-0000-4000-8000-000000000007")
            .replace("@NAME@", "DynUseTest")
            .replace("@SCRIPT@", "Russian")
            .replace("@LANGUAGE@", "Русский");
        let lang_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.22">
	<Language uuid="10000000-0000-4000-8000-000000000011">
		<Properties>
			<Name>Русский</Name>
			<Synonym/>
			<Comment/>
			<LanguageCode>ru</LanguageCode>
		</Properties>
	</Language>
</MetaDataObject>"#;
        fs::create_dir_all(root.join("Languages")).unwrap();
        fs::write(root.join("Languages/Русский.xml"), lang_xml).unwrap();
        (scratch, cfg_use)
    }

    #[test]
    fn v79_numeric_permission_map_omits_only_disabled_undefined() {
        use crate::metadata_model::brace::serialize_row;

        let (root, xml) = v79_source();
        let path = root.join("Configuration.xml");
        fs::write(&path, &xml).unwrap();
        let context = DescriptorContext::new(&root, "2.22").unwrap();
        let bytes = compile_descriptor("Configuration", &path, xml.as_bytes(), &context).unwrap();
        let mut row = parse_row(&bytes).unwrap();
        fn fields(row: &mut Brace) -> &mut Vec<Brace> {
            row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
                .as_list_mut()
                .unwrap()[1]
                .as_list_mut()
                .unwrap()
        }
        // After importing DontUse, 8.5.4 stored 80308. Reimporting with
        // 80327 retained the numeric map. Both also occur with explicit "U".
        for (mode, dialect) in [(80308, "2.21"), (80308, "2.22"), (80327, "2.22")] {
            let export = ExportContext {
                names: NameIndex::from_config_index(&context.index),
                version: dialect.into(),
                compat: compatibility(&context),
            };
            let render =
                |row: &Brace| export_descriptor("Configuration", &serialize_row(row), &export);
            let tuple = fields(&mut row);
            assert_eq!(tuple[0], Brace::num(79));
            tuple[26] = Brace::num(mode);
            tuple[43] = Brace::num(mode);
            tuple[80] = Brace::num(1);
            let expected = render(&row).unwrap();
            let mut numeric = row.clone();
            let map = fields(&mut numeric)[40].as_list_mut().unwrap();
            assert_eq!(map[0], Brace::num(28));
            assert_eq!(map.remove(2).at(&[0, 0]), Some(&Brace::str("U")));
            map[0] = Brace::num(27);
            assert_eq!(render(&numeric).unwrap(), expected);

            for defect in ["count", "order", "flag", "duplicate"] {
                let mut invalid = numeric.clone();
                let map = fields(&mut invalid)[40].as_list_mut().unwrap();
                match defect {
                    "count" => map[0] = Brace::num(28),
                    "order" => map.swap(1, 2),
                    "flag" => {
                        map[1].as_list_mut().unwrap()[1].as_list_mut().unwrap()[1] = Brace::num(0)
                    }
                    "duplicate" => map[1] = map[2].clone(),
                    _ => unreachable!(),
                }
                assert!(render(&invalid).is_err(), "{defect}");
            }
            let mut incoming = numeric.clone();
            let table = fields(&mut incoming)[53].as_list_mut().unwrap();
            let share = table
                .iter_mut()
                .find(|pair| pair.at(&[0]) == Some(&Brace::num(40)))
                .unwrap();
            share.as_list_mut().unwrap()[1] = Brace::flag(true);
            assert!(render(&incoming).is_err());

            // Removing the V79 tail must not broaden the V76 reader.
            let shorter = fields(&mut numeric);
            shorter[0] = Brace::num(76);
            shorter.truncate(77);
            assert!(render(&numeric).is_err());
        }
    }

    #[test]
    fn configuration_v79_round_trips_dynamic_data_restructuring_use_mode() {
        let (scratch, cfg_use) = v79_source();
        let root: &std::path::Path = &scratch;

        for (xml, expected_slot_80, expect_tag) in [
            (cfg_use.clone(), "0", true),
            (
                cfg_use.replace(
                    "<DynamicDataRestructuringUseMode>Use</DynamicDataRestructuringUseMode>",
                    "",
                ),
                "1",
                false,
            ),
            (
                cfg_use.replace(
                    "<DynamicDataRestructuringUseMode>Use</DynamicDataRestructuringUseMode>",
                    "<DynamicDataRestructuringUseMode>DontUse</DynamicDataRestructuringUseMode>",
                ),
                "1",
                false,
            ),
        ] {
            let cfg_path = root.join("Configuration.xml");
            fs::write(&cfg_path, &xml).unwrap();
            let context = DescriptorContext::new(root, "2.22").unwrap();
            let bytes =
                compile_descriptor("Configuration", &cfg_path, xml.as_bytes(), &context).unwrap();
            let row = parse_row(&bytes).unwrap();
            let tuple = row.at(&[3, 1, 1]).unwrap().as_list().unwrap();
            assert_eq!(tuple[0].as_atom(), Some("79"));
            assert_eq!(tuple.len(), 81);
            assert_eq!(tuple[80].as_atom(), Some(expected_slot_80));
            let exported = export_descriptor(
                "Configuration",
                &bytes,
                &ExportContext {
                    names: NameIndex::from_config_index(&context.index),
                    version: "2.22".into(),
                    compat: compatibility(&context),
                },
            )
            .unwrap();
            assert_eq!(
                exported.contains(
                    "<DynamicDataRestructuringUseMode>Use</DynamicDataRestructuringUseMode>"
                ),
                expect_tag
            );
            assert!(!exported.contains(
                "<DynamicDataRestructuringUseMode>DontUse</DynamicDataRestructuringUseMode>"
            ));
        }
    }
}
