//! Project an EDT typeExtension made of checked types and their qualifiers.
use crate::{
    EdtError,
    borrowed_languages::{child, leaf_text, require_unqualified_element, required_text, value},
};
use ibcmd_xml::{AttributeKind, QName, XmlElement, XmlNode};
use std::collections::BTreeSet;

pub(crate) fn checked_type(
    root: &XmlElement,
    controls: &XmlElement,
    extension: &XmlElement,
) -> Result<XmlElement, EdtError> {
    let frames = [root, controls, extension];
    require_unqualified_element(&[root, controls], extension)?;
    if let Some(ordinary) = child(root, "type")?
        && !leaf_text(ordinary)?.trim().is_empty()
    {
        return Err(EdtError::new(
            "adopted DefinedType has a separate local type",
        ));
    }
    let mut members = BTreeSet::new();
    let mut qualifiers = BTreeSet::new();
    let mut nodes = Vec::new();
    for entry in extension_fields(extension)? {
        require_unqualified_element(&frames, entry)?;
        let field = entry.name().raw();
        match field {
            "types" => {
                let mut names = BTreeSet::new();
                for property in extension_fields(entry)? {
                    require_unqualified_element(&[root, controls, extension, entry], property)?;
                    if !matches!(property.name().raw(), "state" | "type")
                        || !names.insert(property.name().raw())
                    {
                        return Err(EdtError::new("invalid DefinedType member control"));
                    }
                }
                if required_text(entry, "state")? != "Checked" {
                    return Err(EdtError::new("unsupported DefinedType member state"));
                }
                let member = required_text(entry, "type")?;
                if member.trim().is_empty()
                    || member.trim() != member
                    || !members.insert(member.clone())
                {
                    return Err(EdtError::new("invalid checked DefinedType member"));
                }
                nodes.push(XmlNode::Element(value("types", &member)?));
            }
            "numberQualifiers" | "stringQualifiers" | "dateQualifiers" => {
                if !qualifiers.insert(field) {
                    return Err(EdtError::new("duplicate DefinedType qualifier group"));
                }
                let allowed: &[&str] = match field {
                    "numberQualifiers" => &["precision", "scale", "nonNegative"],
                    "stringQualifiers" => &["length", "fixed"],
                    _ => &["dateFractions"],
                };
                let mut seen = BTreeSet::new();
                for qualifier in extension_fields(entry)? {
                    require_unqualified_element(&[root, controls, extension, entry], qualifier)?;
                    let name = qualifier.name().raw();
                    if !allowed.contains(&name) || !seen.insert(name) {
                        return Err(EdtError::new(format!(
                            "unsupported DefinedType qualifier {name}"
                        )));
                    }
                    let value = leaf_text(qualifier)?;
                    if field == "dateQualifiers"
                        && !matches!(value.as_str(), "Date" | "Time" | "DateTime")
                    {
                        return Err(EdtError::new("invalid adopted date qualifier"));
                    }
                }
                if seen.is_empty() && field == "numberQualifiers" {
                    return Err(EdtError::new("empty DefinedType qualifier group"));
                }
                nodes.push(XmlNode::Element(entry.clone()));
            }
            _ => {
                return Err(EdtError::new(format!(
                    "unsupported DefinedType extension field {field}"
                )));
            }
        }
    }
    if qualifiers.contains("numberQualifiers") && !members.contains("Number")
        || qualifiers.contains("stringQualifiers") && !members.contains("String")
        || qualifiers.contains("dateQualifiers") && !members.contains("Date")
    {
        return Err(EdtError::new(
            "DefinedType qualifier has no matching checked member",
        ));
    }
    Ok(XmlElement::new(QName::new("type").map_err(EdtError::source)?).with_children(nodes))
}

fn extension_fields(element: &XmlElement) -> Result<Vec<&XmlElement>, EdtError> {
    if element.attributes().iter().any(|attr| {
        !matches!(attr.kind(), AttributeKind::Namespace(None)) || !attr.value().is_empty()
    }) {
        return Err(EdtError::new(
            "unexpected attribute in DefinedType extension data",
        ));
    }
    element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Element(element) => Some(Ok(element)),
            XmlNode::Text(text) if text.value().trim().is_empty() => None,
            _ => Some(Err(EdtError::new(
                "unexpected content in DefinedType extension data",
            ))),
        })
        .collect()
}
