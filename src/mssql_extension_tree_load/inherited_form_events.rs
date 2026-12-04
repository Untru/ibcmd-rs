//! Resolve class-dependent root events of an adopted form whose own XML does
//! not declare a main attribute. The class comes from its actual base row.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use ibcmd_form_body::{form_body::form_body_main_attribute_type_id, parse_form_body_plain};
use ibcmd_xml::{
    Attribute, AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter,
};

use crate::metadata_model::xml::MetadataXml;
use crate::module_blob::inflate_raw;
use crate::mssql_dump::extension::BaseIndexProvider;
use crate::sql::SqlExec;

pub(super) struct InheritedFormEvents {
    pub original: Vec<u8>,
    pub resolved: Arc<Vec<u8>>,
}

pub(super) fn resolve_changed_forms(
    sql: &SqlExec,
    database: &str,
    indexes: &BaseIndexProvider,
    source: &Path,
    active: &Path,
    changed: &[String],
) -> Result<BTreeMap<String, InheritedFormEvents>> {
    let mut result = BTreeMap::new();
    for path in changed {
        let Some(stem) = path.strip_suffix("/Ext/Form.xml") else {
            continue;
        };
        let original = std::fs::read(source.join(path))?;
        let Ok(document) = XmlReader::from_slice(&original) else {
            continue;
        };
        let Some(events) = inherited_root_events(document.root()) else {
            continue;
        };
        if !events
            .children()
            .iter()
            .any(|node| matches!(node, XmlNode::Element(event) if dependent_event(event).is_some()))
        {
            continue;
        }
        let descriptor = format!("{stem}.xml");
        let Some(wanted) = adopted_form_identity(&source.join(&descriptor)) else {
            continue;
        };
        if adopted_form_identity(&active.join(&descriptor)).as_ref() != Some(&wanted) {
            continue;
        }
        let (_, base_uuid) = wanted;
        let Some(body) =
            crate::mssql_dump::fetch_config_row_whole(sql, database, &format!("{base_uuid}.0"))?
        else {
            continue;
        };
        let plain = String::from_utf8(inflate_raw(&body)?)?;
        let parsed = parse_form_body_plain(&plain)?;
        let Some(type_id) = form_body_main_attribute_type_id(&parsed.trailing) else {
            continue;
        };
        let Some(index) = indexes() else {
            continue;
        };
        let Some((class, _)) = index
            .type_index
            .get(&type_id)
            .and_then(|ty| ty.split_once('.'))
        else {
            continue;
        };
        let Some(root) = resolve_root_event_names(document.root(), events, class) else {
            continue;
        };
        let resolved = XmlWriter::to_vec(&document.with_root(root), LexicalPolicy::Preserve)?;
        result.insert(
            path.clone(),
            InheritedFormEvents {
                original,
                resolved: Arc::new(resolved),
            },
        );
    }
    Ok(result)
}

pub(super) fn compiler_sources(
    root: &Path,
    resolved: &BTreeMap<String, InheritedFormEvents>,
) -> HashMap<PathBuf, Arc<Vec<u8>>> {
    resolved
        .iter()
        .map(|(path, form)| (root.join(path), Arc::clone(&form.resolved)))
        .collect()
}

fn adopted_form_identity(path: &Path) -> Option<(uuid::Uuid, uuid::Uuid)> {
    let xml = MetadataXml::parse(&std::fs::read(path).ok()?).ok()?;
    let form = xml.object().ok()?;
    let properties = form.child("Properties")?;
    if xml.root.name != "MetaDataObject"
        || form.name != "Form"
        || properties.child_text("ObjectBelonging")? != "Adopted"
    {
        return None;
    }
    let form_uuid = form.attr("uuid")?.parse::<uuid::Uuid>().ok()?;
    let base_uuid = properties
        .child_text("ExtendedConfigurationObject")?
        .parse::<uuid::Uuid>()
        .ok()?;
    (!form_uuid.is_nil() && !base_uuid.is_nil()).then_some((form_uuid, base_uuid))
}

fn children_named<'a>(
    element: &'a XmlElement,
    name: &'a str,
) -> impl Iterator<Item = &'a XmlElement> {
    element
        .children()
        .iter()
        .filter_map(move |node| match node {
            XmlNode::Element(element) if element.name().raw() == name => Some(element),
            _ => None,
        })
}

fn inherited_root_events(root: &XmlElement) -> Option<&XmlElement> {
    if root.name().raw() != "Form"
        || !root.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Namespace(None))
                && attribute.value() == "http://v8.1c.ru/8.3/xcf/logform"
        })
        || !root.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.raw() == "version")
                && attribute.value() == "2.20"
        })
    {
        return None;
    }
    let base = children_named(root, "BaseForm").collect::<Vec<_>>();
    let [base] = base.as_slice() else {
        return None;
    };
    for scope in [root, *base] {
        if children_named(scope, "Attributes").any(|attributes| {
            attributes
                .children()
                .iter()
                .any(|node| matches!(node, XmlNode::Element(_)))
        }) {
            return None;
        }
    }
    let mut events = children_named(root, "Events");
    let section = events.next()?;
    (events.next().is_none() && section.attributes().is_empty()).then_some(section)
}

fn dependent_event(event: &XmlElement) -> Option<&Attribute> {
    if event.name().raw() != "Event"
        || event
            .attributes()
            .iter()
            .any(|attribute| matches!(attribute.kind(), AttributeKind::Namespace(_)))
    {
        return None;
    }
    event.attributes().iter().find(|attribute| {
        matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.raw() == "name")
            && matches!(attribute.value(), "BeforeWrite" | "BeforeWriteAtServer")
    })
}

fn resolve_root_event_names(
    root: &XmlElement,
    events: &XmlElement,
    class: &str,
) -> Option<XmlElement> {
    let mut changed = false;
    let mut bindings = Vec::new();
    for node in events.children() {
        if let XmlNode::Element(event) = node
            && let Some(name) = dependent_event(event)
        {
            let uuid = ibcmd_form_native::form_event_uuid("Form", class, name.value())?;
            let attributes = event
                .attributes()
                .iter()
                .map(|attribute| {
                    if std::ptr::eq(attribute, name) {
                        Attribute::ordinary(
                            ibcmd_xml::QName::new("name").expect("static XML name"),
                            uuid,
                        )
                    } else {
                        attribute.clone()
                    }
                })
                .collect();
            bindings.push(XmlNode::Element(XmlElement::with_parts(
                event.name().clone(),
                attributes,
                event.children().to_vec(),
            )));
            changed = true;
        } else {
            bindings.push(node.clone());
        }
    }
    changed.then(|| {
        root.with_children(
            root.children()
                .iter()
                .map(|node| {
                    if matches!(node, XmlNode::Element(element) if std::ptr::eq(element, events)) {
                        XmlNode::Element(events.with_children(bindings.clone()))
                    } else {
                        node.clone()
                    }
                })
                .collect(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_document_root_event_gets_its_own_id_without_changing_base_or_items() -> Result<()>
    {
        let xml = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Events><Event name="BeforeWrite" callType="After">AfterWriting</Event></Events><ChildItems><Event name="BeforeWrite">Item</Event></ChildItems><BaseForm><Events><Event name="BeforeWrite">Base</Event></Events></BaseForm></Form>"#;
        let document = XmlReader::from_slice(xml.as_bytes())?;
        let root = document.root();
        let events = inherited_root_events(root).unwrap();
        assert!(resolve_root_event_names(root, events, "cfg:Unknown").is_none());
        for (class, id) in [
            ("cfg:CatalogObject", "9cc34712-da5f-4faa-a653-343d2085fbe8"),
            ("cfg:DocumentObject", "8a5894c9-d2ff-4c1d-b433-89cc352bbfbc"),
        ] {
            let resolved = resolve_root_event_names(root, events, class).unwrap();
            let actual = XmlWriter::to_vec(&document.with_root(resolved), LexicalPolicy::Preserve)?;
            assert_eq!(
                String::from_utf8(actual)?,
                xml.replacen("BeforeWrite", id, 1)
            );
        }
        let own_type = xml.replace("<Events>", "<Attributes><Attribute/></Attributes><Events>");
        let own_type = XmlReader::from_slice(own_type.as_bytes())?;
        assert!(inherited_root_events(own_type.root()).is_none());
        Ok(())
    }
}
