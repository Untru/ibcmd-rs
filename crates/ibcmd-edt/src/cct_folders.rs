use crate::{
    EdtError,
    borrowed_languages::{child, leaf_text, namespace, replace_child, serialize},
    bounded,
};
use ibcmd_xml::{QName, XmlElement, XmlNode, XmlReader};
use std::{collections::BTreeMap, fs, path::Path};

/// Only main-configuration charts. The extension adapter owns adopted objects.
pub(crate) fn prepare<'a>(
    paths: impl Iterator<Item = &'a str>,
    root: &Path,
) -> Result<BTreeMap<String, Vec<u8>>, EdtError> {
    let mut changes = BTreeMap::new();
    for path in paths {
        let Some((folder, file)) = path
            .strip_prefix("ChartsOfCharacteristicTypes/")
            .and_then(|rest| rest.split_once('/'))
        else {
            continue;
        };
        if file.strip_suffix(".mdo") != Some(folder) {
            continue;
        }
        let bytes = fs::read(root.join(path)).map_err(EdtError::source)?;
        if let Some(input) = normalize(&bytes).map_err(|e| EdtError::new(format!("{path}: {e}")))? {
            bounded::validate_xml_source_slice(path, &input)?;
            changes.insert(path.to_owned(), input);
        }
    }
    Ok(changes)
}

fn normalize(bytes: &[u8]) -> Result<Option<Vec<u8>>, EdtError> {
    let doc = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
    let root = doc.root();
    if root.name().local() != "ChartOfCharacteristicTypes"
        || namespace(&[root], root.name().prefix())
            != Some("http://g5.1c.ru/v8/dt/metadata/mdclass")
        || namespace(&[root], None).is_some_and(|uri| !uri.is_empty())
    {
        return Ok(None);
    }
    let Some(tree) =
        child(root, "predefined").map_err(|_| EdtError::new("duplicate predefined block"))?
    else {
        return Ok(None);
    };
    let Some(updated) = visit(tree, "items")? else {
        return Ok(None);
    };
    serialize(&doc.with_root(replace_child(root, updated))).map(Some)
}

// EDT checks a folder's children, whereas an ordinary characteristic must
// supply its own type. The codec spells the empty folder description <type/>.
fn visit(parent: &XmlElement, tag: &str) -> Result<Option<XmlElement>, EdtError> {
    if namespace(&[parent], None).is_some_and(|uri| !uri.is_empty()) {
        return Err(EdtError::new("unexpected predefined namespace"));
    }
    let mut changes = Vec::new();
    for (index, node) in parent.children().iter().enumerate() {
        if let XmlNode::Element(item) = node
            && item.name().raw() == tag
            && let Some(updated) = visit(item, "content")?
        {
            changes.push((index, updated));
        }
    }
    let insert = tag == "content"
        && child(parent, "type")
            .map_err(|_| EdtError::new("duplicate predefined type"))?
            .is_none()
        && child(parent, "isFolder")
            .map_err(|_| EdtError::new("duplicate predefined isFolder"))?
            .map(leaf_text)
            .transpose()
            .map_err(|_| EdtError::new("invalid predefined isFolder"))?
            .as_deref()
            == Some("true");
    if !insert && changes.is_empty() {
        return Ok(None);
    }
    let mut nodes = parent.children().to_vec();
    for (index, item) in changes {
        nodes[index] = XmlNode::Element(item);
    }
    if insert {
        let at = nodes
            .iter()
            .position(|node| matches!(node, XmlNode::Element(el) if el.name().raw() == "content"))
            .unwrap_or(nodes.len());
        let empty = XmlElement::new(QName::new("type").map_err(EdtError::source)?);
        nodes.insert(at, XmlNode::Element(empty));
    }
    Ok(Some(parent.with_children(nodes)))
}
