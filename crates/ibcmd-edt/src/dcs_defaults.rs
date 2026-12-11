//! Native default values omitted by the EDT 2025.2.3 DCS template writer.
use ibcmd_xml::{Attribute, AttributeKind, QName, XmlElement, XmlNode, XmlReader, XmlText};
use rayon::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    EdtError,
    borrowed_languages::{attribute, child, leaf_text, namespace, serialize},
};

const SCHEMA: &str = "http://v8.1c.ru/8.1/data-composition-system/schema";
const SETTINGS: &str = "http://v8.1c.ru/8.1/data-composition-system/settings";
const CORE: &str = "http://v8.1c.ru/8.1/data/core";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const XS: &str = "http://www.w3.org/2001/XMLSchema";

pub(crate) fn write<'a>(root: &Path, files: impl Iterator<Item = &'a str>) -> Result<(), EdtError> {
    let paths: Vec<PathBuf> = files
        .filter(|path| path.ends_with("/Ext/Template.xml"))
        .map(|path| root.join(path))
        .collect();
    write_paths(paths)
}

pub(crate) fn write_in_dir(root: &Path) -> Result<(), EdtError> {
    let mut paths = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).map_err(EdtError::source)? {
            let entry = entry.map_err(EdtError::source)?;
            let path = entry.path();
            let file_type = entry.file_type().map_err(EdtError::source)?;
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file()
                && entry.file_name() == "Template.xml"
                && dir.file_name().is_some_and(|name| name == "Ext")
            {
                paths.push(path);
            }
        }
    }
    paths.sort();
    write_paths(paths)
}

fn write_paths(paths: Vec<PathBuf>) -> Result<(), EdtError> {
    let results: Vec<Result<(), EdtError>> = paths
        .into_par_iter()
        .map(|path| {
            let original = fs::read(&path).map_err(EdtError::source)?;
            if let Some(bytes) = project(&original)? {
                fs::write(path, bytes).map_err(EdtError::source)?;
            }
            Ok(())
        })
        .collect();
    for result in results {
        result?;
    }
    Ok(())
}

fn project(bytes: &[u8]) -> Result<Option<Vec<u8>>, EdtError> {
    let doc = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
    let root = doc.root();
    if root.name().raw() != "DataCompositionSchema"
        || namespace(&[root], None) != Some(SCHEMA)
        || namespace(&[root], Some("dcsset")) != Some(SETTINGS)
        || namespace(&[root], Some("v8")) != Some(CORE)
        || namespace(&[root], Some("xs")) != Some(XS)
        || namespace(&[root], Some("xsi")) != Some(XSI)
    {
        return Ok(None);
    }
    // The inserted names use the native template's schema prefixes. Refuse
    // to project them where nested elements shadow those declarations.
    if shadows_projection_namespaces(root) {
        return Ok(None);
    }
    let mut changed = false;
    let mut nodes = root.children().to_vec();
    for node in &mut nodes {
        let XmlNode::Element(element) = node else {
            continue;
        };
        match element.name().raw() {
            "settingsVariant" => complete_group_periods(element, &mut changed)?,
            "parameter" => complete_parameter_value(root, element, &mut changed)?,
            _ => {}
        }
    }
    if changed {
        serialize(&doc.with_root(root.with_children(nodes))).map(Some)
    } else {
        Ok(None)
    }
}

fn shadows_projection_namespaces(root: &XmlElement) -> bool {
    let mut pending = vec![root];
    while let Some(element) = pending.pop() {
        if element.attributes().iter().any(|attribute| {
            let AttributeKind::Namespace(Some(prefix)) = attribute.kind() else {
                return false;
            };
            match prefix.as_str() {
                "dcsset" => attribute.value() != SETTINGS,
                "xsi" => attribute.value() != XSI,
                "xs" => attribute.value() != XS,
                _ => false,
            }
        }) {
            return true;
        }
        pending.extend(element.children().iter().filter_map(|node| match node {
            XmlNode::Element(child) => Some(child),
            _ => None,
        }));
    }
    false
}

fn complete_parameter_value(
    root: &XmlElement,
    parameter: &mut XmlElement,
    changed: &mut bool,
) -> Result<(), EdtError> {
    let Some(value_type) = child(parameter, "valueType")? else {
        return Ok(());
    };
    if namespace(&[root, parameter], None) != Some(SCHEMA)
        || namespace(&[root, parameter, value_type], None) != Some(SCHEMA)
    {
        return Ok(());
    }
    let mut members = value_type.children().iter().filter_map(|node| match node {
        XmlNode::Element(ty)
            if ty.name().local() != "DateQualifiers"
                || namespace(&[root, parameter, value_type, ty], ty.name().prefix())
                    != Some(CORE) =>
        {
            Some(ty)
        }
        _ => None,
    });
    let Some(ty) = members.next() else {
        return Ok(());
    };
    let frames = &[root, parameter, value_type, ty];
    if members.next().is_some()
        || ty.name().local() != "Type"
        || namespace(frames, ty.name().prefix()) != Some(CORE)
        || child(parameter, "value")?.is_some()
    {
        return Ok(());
    }
    if ty
        .attributes()
        .iter()
        .any(|attribute| matches!(attribute.kind(), AttributeKind::Ordinary(_)))
    {
        return Ok(());
    }
    let [XmlNode::Text(name)] = ty.children() else {
        return Ok(());
    };
    let Some((prefix, "dateTime")) = name.value().split_once(':') else {
        return Ok(());
    };
    if namespace(frames, Some(prefix)) != Some(XS) {
        return Ok(());
    }
    insert_after(
        parameter,
        "valueType",
        [element("value", "xsi:nil", "true", None)?],
    )?;
    *changed = true;
    Ok(())
}

fn group_with_defaults(node: &XmlElement) -> Result<Option<XmlElement>, EdtError> {
    if node.name().raw() == "dcsset:item"
        && attribute(node, "xsi:type") == Some("dcsset:GroupItemField")
        && child(node, "dcsset:periodAdditionType")?
            .map(leaf_text)
            .transpose()?
            .as_deref()
            == Some("None")
        && child(node, "dcsset:periodAdditionBegin")?.is_none()
        && child(node, "dcsset:periodAdditionEnd")?.is_none()
    {
        let empty_period =
            |name| element(name, "xsi:type", "xs:dateTime", Some("0001-01-01T00:00:00"));
        let mut node = node.clone();
        insert_after(
            &mut node,
            "dcsset:periodAdditionType",
            [
                empty_period("dcsset:periodAdditionBegin")?,
                empty_period("dcsset:periodAdditionEnd")?,
            ],
        )?;
        return Ok(Some(node));
    }
    Ok(None)
}

fn complete_group_periods(node: &mut XmlElement, changed: &mut bool) -> Result<(), EdtError> {
    struct Frame<'a> {
        node: &'a XmlElement,
        pending: std::slice::Iter<'a, XmlNode>,
        children: Vec<XmlNode>,
    }
    impl<'a> Frame<'a> {
        fn new(node: &'a XmlElement) -> Self {
            Self {
                node,
                pending: node.children().iter(),
                children: Vec::with_capacity(node.children().len()),
            }
        }
    }
    let mut stack = vec![Frame::new(node)];
    loop {
        let frame = stack.last_mut().expect("a settings frame is active");
        match frame.pending.next() {
            Some(XmlNode::Element(child)) => {
                if let Some(replacement) = group_with_defaults(child)? {
                    frame.children.push(XmlNode::Element(replacement));
                    *changed = true;
                } else {
                    stack.push(Frame::new(child));
                }
            }
            Some(other) => frame.children.push(other.clone()),
            None => {
                let done = stack.pop().expect("the settings frame has been completed");
                let replacement = done.node.with_children(done.children);
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(XmlNode::Element(replacement));
                } else {
                    *node = replacement;
                    return Ok(());
                }
            }
        }
    }
}

fn element(
    name: &str,
    attribute: &str,
    value: &str,
    text: Option<&str>,
) -> Result<XmlNode, EdtError> {
    Ok(XmlNode::Element(XmlElement::with_parts(
        QName::new(name).map_err(EdtError::source)?,
        vec![Attribute::ordinary(
            QName::new(attribute).map_err(EdtError::source)?,
            value,
        )],
        text.map(|text| XmlNode::Text(XmlText::new(text)))
            .into_iter()
            .collect(),
    )))
}

fn insert_after<const N: usize>(
    parent: &mut XmlElement,
    preceding: &str,
    values: [XmlNode; N],
) -> Result<(), EdtError> {
    let mut children = parent.children().to_vec();
    let index = children
        .iter()
        .position(|node| matches!(node, XmlNode::Element(el) if el.name().raw() == preceding))
        .ok_or_else(|| EdtError::new(format!("missing DCS property {preceding}")))?;
    let indent = index
        .checked_sub(1)
        .and_then(|index| match &children[index] {
            XmlNode::Text(text) if text.value().trim().is_empty() => Some(children[index].clone()),
            _ => None,
        });
    children.splice(
        index + 1..index + 1,
        values
            .into_iter()
            .flat_map(|value| [indent.clone(), Some(value)].into_iter().flatten()),
    );
    *parent = parent.with_children(children);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_date_and_group_bounds_acquire_native_defaults() {
        let xml = br#"<DataCompositionSchema
      xmlns="http://v8.1c.ru/8.1/data-composition-system/schema"
      xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings"
      xmlns:v8="http://v8.1c.ru/8.1/data/core"
      xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
      xmlns:xs="http://www.w3.org/2001/XMLSchema">
      <parameter><name>AsOf</name><valueType><v8:Type>xs:dateTime</v8:Type></valueType></parameter>
      <parameter><name>Alias</name><valueType>
        <core:Type xmlns:core="http://v8.1c.ru/8.1/data/core" xmlns:q="http://www.w3.org/2001/XMLSchema">q:dateTime</core:Type>
      </valueType></parameter>
      <parameter><name>Limit</name><valueType><v8:Type>xs:decimal</v8:Type></valueType></parameter>
      <parameter><name>Mixed</name><valueType xmlns:core="http://v8.1c.ru/8.1/data/core">
        <v8:Type>xs:dateTime</v8:Type><core:TypeSet>custom:Allowed</core:TypeSet>
      </valueType></parameter>
      <parameter xmlns="urn:foreign"><name>Foreign</name>
        <valueType xmlns="http://v8.1c.ru/8.1/data-composition-system/schema">
          <v8:Type>xs:dateTime</v8:Type>
        </valueType>
      </parameter>
      <parameter><name>Fixed</name><valueType><v8:Type>xs:dateTime</v8:Type></valueType>
        <value xsi:type="xs:dateTime">2026-10-01T00:00:00</value>
      </parameter>
      <settingsVariant><dcsset:settings>
        <dcsset:item xsi:type="dcsset:GroupItemField">
          <dcsset:periodAdditionType>None</dcsset:periodAdditionType>
        </dcsset:item>
        <dcsset:item xsi:type="dcsset:GroupItemField">
          <dcsset:periodAdditionType>None</dcsset:periodAdditionType>
          <dcsset:periodAdditionBegin xsi:type="xs:dateTime">2026-10-01T00:00:00</dcsset:periodAdditionBegin>
        </dcsset:item>
      </dcsset:settings></settingsVariant>
      </DataCompositionSchema>"#;
        let result = project(xml).unwrap().unwrap();
        let text = String::from_utf8_lossy(&result);
        assert_eq!(text.matches("xsi:nil=\"true\"").count(), 2);
        assert_eq!(text.matches("0001-01-01T00:00:00").count(), 2);
        assert_eq!(text.matches("2026-10-01T00:00:00").count(), 2);
        assert!(project(&result).unwrap().is_none());
    }
}
