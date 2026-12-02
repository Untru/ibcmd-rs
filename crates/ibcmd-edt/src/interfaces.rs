//! Strict verbatim transport for ordinary-application `Interfaces/<Name>.xml`
//! descriptors, matching authentic EDT `unknown/Interfaces/<Name>.xml` +
//! `Configuration.mdo` `<interfaces>Interface.<Name></interfaces>`.
use crate::{EdtError, bounded, disk::Inventory};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use morph1c_core::ir::{Configuration, value::PropertyValue};
use morph1c_core::spec::metadata::configuration::F_CHILD_OBJECTS;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub(crate) const DESIGNER_PREFIX: &str = "Interfaces/";
pub(crate) const EDT_PREFIX: &str = "unknown/Interfaces/";

pub(crate) fn is_edt_interface_path(path: &str) -> bool {
    path.starts_with(EDT_PREFIX)
}

pub(crate) fn declared_interfaces(config: &Configuration) -> Result<BTreeSet<String>, EdtError> {
    let root = config
        .objects
        .iter()
        .find(|object| object.kind.as_str() == "Configuration")
        .ok_or_else(|| EdtError::new("no Configuration root"))?;
    let mut names = BTreeSet::new();
    if let Some(PropertyValue::List(rows)) = root.get(F_CHILD_OBJECTS) {
        for row in rows {
            if let PropertyValue::List(cells) = row
                && cells.len() == 2
                && let (PropertyValue::Str(kind), PropertyValue::Str(name)) = (&cells[0], &cells[1])
                && kind == "Interface"
            {
                bounded::component(name)?;
                if !names.insert(name.clone()) {
                    return Err(EdtError::new(format!(
                        "duplicate Interface declaration {name:?} in Configuration"
                    )));
                }
            }
        }
    }
    Ok(names)
}

fn parse_interface_filename<'a>(path: &'a str, prefix: &str) -> Result<&'a str, EdtError> {
    let rest = path
        .strip_prefix(prefix)
        .ok_or_else(|| EdtError::new(format!("{path}: unexpected interface path")))?;
    if rest.contains('/') {
        return Err(EdtError::new(format!(
            "{path}: nested files under {prefix} are unsupported"
        )));
    }
    let name = rest
        .strip_suffix(".xml")
        .ok_or_else(|| EdtError::new(format!("{path}: interface descriptor must end in .xml")))?;
    bounded::component(name)?;
    Ok(name)
}

pub(crate) fn validate_interface_xml(
    path: &str,
    expected_name: &str,
    bytes: &[u8],
) -> Result<(), EdtError> {
    let doc = ibcmd_xml::XmlReader::from_slice(bytes)
        .map_err(|error| EdtError::new(format!("{path}: invalid Interface XML: {error}")))?;
    let root = doc.root();
    if root.name().local() != "MetaDataObject" {
        return Err(EdtError::new(format!(
            "{path}: expected <MetaDataObject> root for Interface descriptor"
        )));
    }
    let iface = root
        .children()
        .iter()
        .find_map(|node| match node {
            ibcmd_xml::XmlNode::Element(el) if el.name().local() == "Interface" => Some(el),
            _ => None,
        })
        .ok_or_else(|| EdtError::new(format!("{path}: missing <Interface> element")))?;
    let uuid = iface
        .attributes()
        .iter()
        .find(|attr| {
            matches!(
                attr.kind(),
                ibcmd_xml::AttributeKind::Ordinary(name) if name.local() == "uuid"
            )
        })
        .map(|attr| attr.value())
        .ok_or_else(|| EdtError::new(format!("{path}: <Interface> missing uuid attribute")))?;
    if uuid.trim().is_empty() {
        return Err(EdtError::new(format!(
            "{path}: <Interface> has empty uuid attribute"
        )));
    }
    let props = iface
        .children()
        .iter()
        .find_map(|node| match node {
            ibcmd_xml::XmlNode::Element(el) if el.name().local() == "Properties" => Some(el),
            _ => None,
        })
        .ok_or_else(|| EdtError::new(format!("{path}: <Interface> missing <Properties>")))?;
    let name_el = props
        .children()
        .iter()
        .find_map(|node| match node {
            ibcmd_xml::XmlNode::Element(el) if el.name().local() == "Name" => Some(el),
            _ => None,
        })
        .ok_or_else(|| EdtError::new(format!("{path}: <Interface>/<Properties> missing <Name>")))?;
    let actual_name = name_el
        .children()
        .iter()
        .filter_map(|node| match node {
            ibcmd_xml::XmlNode::Text(t) => Some(t.value()),
            _ => None,
        })
        .collect::<String>();
    if actual_name != expected_name {
        return Err(EdtError::new(format!(
            "{path}: Interface <Name> {actual_name:?} disagrees with filename {expected_name:?}"
        )));
    }
    Ok(())
}

pub(crate) fn collect_from_tree(
    tree: &SourceTree,
    prefix: &str,
    config: &Configuration,
) -> Result<BTreeMap<String, Vec<u8>>, EdtError> {
    let declared = declared_interfaces(config)?;
    let mut found = BTreeMap::new();
    for entry in tree
        .entries()
        .iter()
        .filter(|e| e.path().as_str().starts_with(prefix))
    {
        let path = entry.path().as_str();
        let name = parse_interface_filename(path, prefix)?;
        validate_interface_xml(path, name, entry.bytes())?;
        if !declared.contains(name) {
            return Err(EdtError::new(format!(
                "{path}: Interface file is not declared in Configuration ChildObjects"
            )));
        }
        found.insert(name.to_owned(), entry.bytes().to_vec());
    }
    for name in &declared {
        if !found.contains_key(name) {
            return Err(EdtError::new(format!(
                "{prefix}{name}.xml: declared Interface is missing on disk"
            )));
        }
    }
    Ok(found)
}

pub(crate) fn collect_from_inventory(
    inventory: &Inventory,
    prefix: &str,
    config: &Configuration,
) -> Result<BTreeMap<String, Vec<u8>>, EdtError> {
    let declared = declared_interfaces(config)?;
    let mut found = BTreeMap::new();
    for (index, entry) in inventory
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.path.starts_with(prefix))
    {
        let name = parse_interface_filename(&entry.path, prefix)?;
        let bytes = inventory.read_entry(index)?;
        validate_interface_xml(&entry.path, name, &bytes)?;
        if !declared.contains(name) {
            return Err(EdtError::new(format!(
                "{}: Interface file is not declared in Configuration ChildObjects",
                entry.path
            )));
        }
        found.insert(name.to_owned(), bytes);
    }
    for name in &declared {
        if !found.contains_key(name) {
            return Err(EdtError::new(format!(
                "{prefix}{name}.xml: declared Interface is missing on disk"
            )));
        }
    }
    Ok(found)
}

pub(crate) fn write_to_dir(
    dest_root: &Path,
    prefix: &str,
    interfaces: &BTreeMap<String, Vec<u8>>,
) -> Result<(), EdtError> {
    if interfaces.is_empty() {
        return Ok(());
    }
    let dir = dest_root.join(prefix.trim_end_matches('/'));
    fs::create_dir_all(&dir).map_err(EdtError::source)?;
    for (name, bytes) in interfaces {
        fs::write(dir.join(format!("{name}.xml")), bytes).map_err(EdtError::source)?;
    }
    Ok(())
}

pub(crate) fn entries_for_tree(
    prefix: &str,
    interfaces: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<SourceEntry>, EdtError> {
    let mut out = Vec::with_capacity(interfaces.len());
    for (name, bytes) in interfaces {
        let path = SourcePath::new(format!("{prefix}{name}.xml")).map_err(EdtError::source)?;
        out.push(SourceEntry::from_bytes(path, bytes.clone()).map_err(EdtError::source)?);
    }
    Ok(out)
}
