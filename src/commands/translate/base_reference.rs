//! Build the private main-project view consumed by the CFE compiler.
//! The source settings and metadata outside this view remain authoritative
//! for a full conversion of the main configuration.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use ibcmd_xml::source_tree::{SourceEntry, SourceTree, SourceTreeWriter};
use ibcmd_xml::{
    Attribute, AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter,
};

use crate::conversion::{PreparedEdtImport, prepare_edt_main_import_stage};

pub(super) fn prepare(
    base: &SourceTree,
    scratch: &Path,
    profile: &str,
) -> Result<PreparedEdtImport> {
    let entries = base
        .entries()
        .iter()
        .map(|entry| project(entry).with_context(|| format!("EDT base {}", entry.path())))
        .collect::<Result<Vec<_>>>()?;
    let reference = super::invalidate_edt_provenance(base, SourceTree::new(entries)?)?;
    let path = scratch.join("base-reference-project");
    SourceTreeWriter::publish_new(&reference, &path)?;
    prepare_edt_main_import_stage(&path, profile)
}

fn project(entry: &SourceEntry) -> Result<SourceEntry> {
    let path = entry.path().as_str();
    let Some((family, _)) = path
        .strip_prefix("src/")
        .and_then(|path| path.split_once('/'))
    else {
        return Ok(entry.clone());
    };
    if !path.ends_with(".mdo")
        || !matches!(
            family,
            "Catalogs" | "Documents" | "ExchangePlans" | "InformationRegisters"
        )
    {
        return Ok(entry.clone());
    }
    let document = XmlReader::from_slice(entry.bytes())?;
    let root = document.root();
    let kind = root.name().local();
    let mut needs_value_namespace = false;
    let children = root
        .children()
        .iter()
        // The CFE lookup consumes IDs, field types and form layouts.
        .filter(|node| {
            !matches!(kind, "Catalog" | "Document") || !matches_element(node, "characteristics")
        })
        .map(|node| {
            let XmlNode::Element(field) = node else {
                return Ok(node.clone());
            };
            match (kind, field.name().raw()) {
                ("ExchangePlan", "attributes") => Ok(XmlNode::Element(
                    field.with_children(
                        field
                            .children()
                            .iter()
                            .filter(|node| !matches_element(node, "choiceParameters"))
                            .cloned()
                            .collect(),
                    ),
                )),
                ("Catalog", "attributes")
                | ("InformationRegister", "dimensions" | "resources" | "attributes") => {
                    defaults(field, &mut needs_value_namespace).map(XmlNode::Element)
                }
                _ => Ok(node.clone()),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    if children == root.children() {
        return Ok(entry.clone());
    }
    let mut attributes = root.attributes().to_vec();
    if needs_value_namespace {
        add_namespace(&mut attributes, "core", "http://g5.1c.ru/v8/dt/mcore")?;
        add_namespace(
            &mut attributes,
            "xsi",
            "http://www.w3.org/2001/XMLSchema-instance",
        )?;
    }
    let root = XmlElement::with_parts(root.name().clone(), attributes, children);
    let bytes = XmlWriter::to_vec(&document.with_root(root), LexicalPolicy::Preserve)?;
    Ok(SourceEntry::from_bytes(entry.path().clone(), bytes)?)
}

fn matches_element(node: &XmlNode, name: &str) -> bool {
    matches!(node, XmlNode::Element(element) if element.name().raw() == name)
}

fn add_namespace(attributes: &mut Vec<Attribute>, prefix: &str, uri: &str) -> Result<()> {
    if let Some(declared) = attributes.iter().find(|attribute| {
        matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == prefix)
    }) {
        ensure!(declared.value() == uri, "unexpected namespace for {prefix}");
    } else {
        attributes.push(Attribute::namespace(Some(prefix.into()), uri));
    }
    Ok(())
}

fn defaults(field: &XmlElement, needs_namespace: &mut bool) -> Result<XmlElement> {
    let mut children = field.children().to_vec();
    // The typed reader requires these cells. EDT can omit undefined values.
    for name in ["minValue", "maxValue", "fillValue"] {
        if !children.iter().any(|node| matches_element(node, name)) {
            *needs_namespace = true;
            children.push(XmlNode::Element(XmlElement::with_parts(
                QName::new(name).map_err(anyhow::Error::msg)?,
                vec![Attribute::ordinary(
                    QName::new("xsi:type").map_err(anyhow::Error::msg)?,
                    "core:UndefinedValue",
                )],
                Vec::new(),
            )));
        }
    }
    Ok(field.with_children(children))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_xml::source_tree::SourcePath;

    #[test]
    fn context_keeps_field_types_and_observed_values() {
        for (family, kind, omitted, field) in [
            ("Catalogs", "Catalog", "characteristics", "attributes"),
            ("Documents", "Document", "characteristics", "attributes"),
            (
                "ExchangePlans",
                "ExchangePlan",
                "choiceParameters",
                "attributes",
            ),
        ] {
            let option = format!("<{omitted}><name>IgnoredByLookup</name></{omitted}>");
            let (object_option, field_option) = if kind == "ExchangePlan" {
                ("", option.as_str())
            } else {
                (option.as_str(), "")
            };
            let mdo = format!(
                r#"<mdclass:{kind} xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="b1000000-0000-4000-8000-000000000001"><name>Probe</name>{object_option}<{field} uuid="b1000000-0000-4000-8000-000000000002"><name>Key</name><type><types>String</types></type><minValue>Authored</minValue>{field_option}</{field}></mdclass:{kind}>"#
            );
            let path = SourcePath::new(format!("src/{family}/Probe/Probe.mdo")).unwrap();
            let source = SourceEntry::from_bytes(path, mdo.into_bytes()).unwrap();
            let result = project(&source).unwrap();
            let projected = std::str::from_utf8(result.bytes()).unwrap();
            assert!(!projected.contains("IgnoredByLookup"));
            assert!(projected.contains(r#"uuid="b1000000-0000-4000-8000-000000000002""#));
            assert!(projected.contains("<types>String</types>"));
            assert!(projected.contains("<minValue>Authored</minValue>"));
            if kind == "Catalog" {
                assert!(projected.contains(r#"<maxValue xsi:type="core:UndefinedValue""#));
                assert!(projected.contains(r#"<fillValue xsi:type="core:UndefinedValue""#));
                assert_eq!(projected.matches("xmlns:core=").count(), 1);
            }
        }
    }
}
