//! Adoption controls carried by EDT's inline enumeration values.

use crate::{
    EdtError,
    borrowed_languages::{
        attribute, child, insert_before, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, value,
    },
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use std::collections::{BTreeMap, BTreeSet};

const EXTENSION: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

pub(crate) struct EnumValues(BTreeMap<ObjectUuid, EnumValue>);

struct EnumValue {
    name: String,
    adoption: Option<Adoption>,
}

struct Adoption {
    base: ObjectUuid,
    has_synonym: bool,
}

impl EnumValues {
    /// Give the ordinary codec each value's metadata without its adoption controls.
    pub(crate) fn prepare(root: &XmlElement) -> Result<(XmlElement, Self), EdtError> {
        let mut values = BTreeMap::new();
        let mut names = BTreeSet::new();
        let mut bases = BTreeSet::new();
        let mut nodes = Vec::with_capacity(root.children().len());
        for node in root.children() {
            let XmlNode::Element(element) = node else {
                nodes.push(node.clone());
                continue;
            };
            if element.name().local() != "enumValues" {
                nodes.push(node.clone());
                continue;
            }
            require_unqualified_element(&[root], element)?;
            let uuid = object_uuid(element, "uuid")?;
            let name = required_text(element, "name")?;
            if name.trim().is_empty() || !names.insert(name.clone()) {
                return Err(EdtError::new("invalid or duplicate EDT EnumValue name"));
            }

            let adoption = Adoption::read(root, element, uuid)?;
            let ordinary = if let Some(adoption) = &adoption {
                if !bases.insert(adoption.base) {
                    return Err(EdtError::new("duplicate EDT EnumValue base UUID"));
                }
                let sparse = remove_child(&remove_child(element, "extension"), "objectBelonging");
                let attrs = sparse
                    .attributes()
                    .iter()
                    .filter(|attr| !matches!(attr.kind(), AttributeKind::Ordinary(name) if name.raw() == "extendedConfigurationObject"))
                    .cloned()
                    .collect();
                XmlElement::with_parts(sparse.name().clone(), attrs, sparse.children().to_vec())
            } else {
                element.clone()
            };
            if values.insert(uuid, EnumValue { name, adoption }).is_some() {
                return Err(EdtError::new("duplicate EDT EnumValue UUID"));
            }
            nodes.push(XmlNode::Element(ordinary));
        }
        Ok((root.with_children(nodes), Self(values)))
    }

    /// Restore only the adoption metadata stripped before the ordinary conversion.
    pub(crate) fn restore(&self, object: &XmlElement) -> Result<XmlElement, EdtError> {
        let Some(children) = child(object, "ChildObjects")? else {
            return if self.0.is_empty() {
                Ok(object.clone())
            } else {
                Err(EdtError::new("missing generated EnumValue roster"))
            };
        };
        let mut seen = BTreeSet::new();
        let mut nodes = Vec::with_capacity(children.children().len());
        for node in children.children() {
            let XmlNode::Element(element) = node else {
                nodes.push(node.clone());
                continue;
            };
            if element.name().raw() != "EnumValue" {
                nodes.push(node.clone());
                continue;
            }
            let uuid = object_uuid(element, "uuid")?;
            let entry = self
                .0
                .get(&uuid)
                .ok_or_else(|| EdtError::new("unexpected generated EnumValue UUID"))?;
            let properties = child(element, "Properties")?
                .ok_or_else(|| EdtError::new("generated EnumValue is missing Properties"))?;
            if !seen.insert(uuid) || required_text(properties, "Name")? != entry.name {
                return Err(EdtError::new(
                    "generated EnumValue identity differs from EDT",
                ));
            }
            let restored = match &entry.adoption {
                Some(adoption) => adoption.restore(element, properties)?,
                None => element.clone(),
            };
            nodes.push(XmlNode::Element(restored));
        }
        if seen.len() != self.0.len() {
            return Err(EdtError::new("generated EnumValue roster is incomplete"));
        }
        Ok(replace_child(object, children.with_children(nodes)))
    }
}

impl Adoption {
    fn read(
        root: &XmlElement,
        element: &XmlElement,
        uuid: ObjectUuid,
    ) -> Result<Option<Self>, EdtError> {
        let controls = child(element, "extension")?;
        let belongs = child(element, "objectBelonging")?;
        let has_base = attribute(element, "extendedConfigurationObject").is_some();
        let (Some(controls), Some(belongs), true) = (controls, belongs, has_base) else {
            return if controls.is_none() && belongs.is_none() && !has_base {
                Ok(None)
            } else {
                Err(EdtError::new("incomplete EDT EnumValue adoption"))
            };
        };
        let base = object_uuid(element, "extendedConfigurationObject")?;
        if uuid == base || leaf_text(belongs)? != "Adopted" {
            return Err(EdtError::new("invalid EDT EnumValue adoption"));
        }

        let ancestors = [root, element];
        let frames = [root, element, controls];
        let mut attrs = controls
            .attributes()
            .iter()
            .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)));
        let valid_type = attrs.next().is_some_and(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name)
                if name.local() == "type" && name.prefix().is_some()
                    && namespace(&frames, name.prefix()) == Some(XSI))
                && attr.value().split_once(':').is_some_and(|(prefix, class)| {
                    class == "MdObjectExtension"
                        && namespace(&frames, Some(prefix)) == Some(EXTENSION)
                })
        });
        if !valid_type || attrs.next().is_some() {
            return Err(EdtError::new("invalid EDT EnumValue extension type"));
        }

        let mut binding = false;
        let mut has_synonym = false;
        for node in controls.children() {
            let XmlNode::Element(flag) = node else {
                if matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()) {
                    continue;
                }
                return Err(EdtError::new("invalid EDT EnumValue extension controls"));
            };
            require_unqualified_element(&frames, flag)?;
            match (flag.name().raw(), leaf_text(flag)?.as_str()) {
                ("extendedConfigurationObject", "Checked") if !binding => binding = true,
                ("synonym", "Extended") if !has_synonym => has_synonym = true,
                _ => return Err(EdtError::new("unsupported EDT EnumValue extension flag")),
            }
        }

        let mut synonym_present = false;
        for node in element.children() {
            let XmlNode::Element(field) = node else {
                if matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()) {
                    continue;
                }
                return Err(EdtError::new("invalid adopted EDT EnumValue content"));
            };
            require_unqualified_element(&ancestors, field)?;
            match field.name().raw() {
                "name" | "comment" | "objectBelonging" | "extension" => {}
                "synonym" => {
                    synonym_present = true;
                    for field_node in field.children() {
                        if let XmlNode::Element(part) = field_node {
                            require_unqualified_element(&[root, element, field], part)?;
                        }
                    }
                }
                property => {
                    return Err(EdtError::new(format!(
                        "unsupported adopted EDT EnumValue property {property}"
                    )));
                }
            }
        }
        if !binding || has_synonym != synonym_present {
            return Err(EdtError::new(
                "EDT EnumValue controls do not match the properties",
            ));
        }
        if child(element, "comment")?.is_some_and(|comment| leaf_text(comment).is_err())
            || element.attributes().iter().any(|attr| {
                matches!(attr.kind(), AttributeKind::Ordinary(name)
                    if !matches!(name.raw(), "uuid" | "extendedConfigurationObject"))
            })
        {
            return Err(EdtError::new("invalid adopted EDT EnumValue metadata"));
        }
        Ok(Some(Self { base, has_synonym }))
    }

    fn restore(
        &self,
        element: &XmlElement,
        properties: &XmlElement,
    ) -> Result<XmlElement, EdtError> {
        if child(properties, "ObjectBelonging")?.is_some()
            || child(properties, "ExtendedConfigurationObject")?.is_some()
            || self.has_synonym && child(properties, "Synonym")?.is_none()
        {
            return Err(EdtError::new(
                "unexpected generated EnumValue adoption data",
            ));
        }
        // Designer inserts the binding after Comment and keeps only properties
        // controlled by the adoption header.
        let mut sparse = properties.clone();
        for node in properties.children() {
            if let XmlNode::Element(field) = node
                && !matches!(field.name().raw(), "Name" | "Comment")
                && !(self.has_synonym && field.name().raw() == "Synonym")
            {
                sparse = remove_child(&sparse, field.name().raw());
            }
        }
        let sparse = insert_before(&sparse, "Name", value("ObjectBelonging", "Adopted")?)?;
        child(&sparse, "Comment")?
            .ok_or_else(|| EdtError::new("generated EnumValue is missing Comment"))?;
        let mut nodes = sparse.children().to_vec();
        let index = nodes
            .iter()
            .position(
                |node| matches!(node, XmlNode::Element(field) if field.name().raw() == "Comment"),
            )
            .expect("checked the generated Comment property");
        let indent = index.checked_sub(1).and_then(|index| match &nodes[index] {
            XmlNode::Text(text) if text.value().trim().is_empty() => Some(nodes[index].clone()),
            _ => None,
        });
        nodes.insert(
            index + 1,
            XmlNode::Element(value(
                "ExtendedConfigurationObject",
                &self.base.to_string(),
            )?),
        );
        if let Some(indent) = indent {
            nodes.insert(index + 1, indent);
        }
        let element = replace_child(element, sparse.with_children(nodes));
        if let Some(info) = child(&element, "InternalInfo")? {
            if !info.attributes().is_empty() || !info.children().is_empty() {
                return Err(EdtError::new("unexpected generated EnumValue InternalInfo"));
            }
            return Ok(element);
        }
        let empty = XmlReader::from_slice(b"<InternalInfo/>").map_err(EdtError::source)?;
        insert_before(&element, "Properties", empty.root().clone())
    }
}

fn object_uuid(element: &XmlElement, name: &str) -> Result<ObjectUuid, EdtError> {
    let text = attribute(element, name)
        .ok_or_else(|| EdtError::new(format!("EnumValue is missing {name}")))?;
    ObjectUuid::parse(text).map_err(EdtError::source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::borrowed_languages::serialize;

    const FIXTURE: &[u8] =
        include_bytes!("../../../tests/fixtures/extension-adoption/adopted-enum/ProbeEnum.mdo");
    const ORDINARY: &[u8] =
        include_bytes!("../../../tests/fixtures/extension-adoption/adopted-enum/ordinary.xml");
    const ADOPTED: &[u8] =
        include_bytes!("../../../tests/fixtures/extension-adoption/adopted-enum/expected.xml");

    #[test]
    fn restores_sparse_adopted_enum_values_and_preserves_owned_value() {
        let source = XmlReader::from_slice(FIXTURE).unwrap();
        let (sanitized, values) = EnumValues::prepare(source.root()).unwrap();
        for node in sanitized.children() {
            if let XmlNode::Element(element) = node
                && element.name().raw() == "enumValues"
            {
                assert!(attribute(element, "extendedConfigurationObject").is_none());
                assert!(child(element, "extension").unwrap().is_none());
            }
        }
        let output = XmlReader::from_slice(ORDINARY).unwrap();
        let restored = values.restore(output.root()).unwrap();
        assert_eq!(serialize(&output.with_root(restored)).unwrap(), ADOPTED);
    }

    #[test]
    fn rejects_unpaired_synonym_and_spoofed_extension_namespace() {
        let input = std::str::from_utf8(FIXTURE).unwrap();
        for invalid in [
            input.replace("<synonym>Extended</synonym>", ""),
            input.replace(EXTENSION, "urn:foreign-metadata"),
            input.replace("MdObjectExtension", "EnumExtension"),
            input.replace(
                "b4400000-0000-4000-8000-00000000000b",
                "e4400000-0000-4000-8000-00000000000b",
            ),
        ] {
            let input = XmlReader::from_slice(invalid.as_bytes()).unwrap();
            assert!(EnumValues::prepare(input.root()).is_err());
        }
    }

    #[test]
    fn rejects_missing_or_renamed_generated_value() {
        let input = XmlReader::from_slice(FIXTURE).unwrap();
        let (_, values) = EnumValues::prepare(input.root()).unwrap();
        let original = std::str::from_utf8(ORDINARY).unwrap();
        for invalid in [
            original.replace("<Name>Other</Name>", "<Name>Renamed</Name>"),
            original.replace(
                "e4400000-0000-4000-8000-00000000000b",
                "e4400000-0000-4000-8000-00000000000d",
            ),
        ] {
            let output = XmlReader::from_slice(invalid.as_bytes()).unwrap();
            assert!(values.restore(output.root()).is_err());
        }
    }
}
