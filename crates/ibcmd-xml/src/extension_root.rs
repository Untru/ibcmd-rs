//! Semantic admission of extension root edits; it grants no SQL permission.
use crate::source_comparison::{documents_equal, source_elements_equal};
use crate::{AttributeKind, QName, XmlDocument, XmlElement, XmlNode, XmlReader};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RootChildReference {
    pub kind: String,
    pub name: String,
}
#[derive(Debug, PartialEq, Eq)]
pub struct ExtensionRootEdit {
    pub version: Option<(String, String)>,
    pub detailed_information: Option<DetailedInformationEdit>,
    pub retained_children: Vec<RootChildReference>,
    pub added_children: Vec<RootChildReference>,
    pub removed_children: Vec<RootChildReference>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DetailedInformationEdit {
    pub before: Vec<(String, String)>,
    pub after: Vec<(String, String)>,
}
fn references(configuration: &XmlElement) -> Result<Vec<RootChildReference>, Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut references = Vec::new();
    for element in elements(one(configuration, "ChildObjects")?) {
        if !element
            .children()
            .iter()
            .all(|node| matches!(node, XmlNode::Text(_)))
        {
            continue;
        }
        let name = element
            .children()
            .iter()
            .filter_map(|node| match node {
                XmlNode::Text(text) => Some(text.value()),
                _ => None,
            })
            .collect::<String>();
        if name.is_empty() || name.contains(['/', '\\', ':']) || matches!(name.as_str(), "." | "..")
        {
            return Err(vec![format!(
                "ChildObjects/{} has an invalid reference",
                element.name().raw()
            )]);
        }
        let reference = RootChildReference {
            kind: element.name().raw().into(),
            name,
        };
        if !seen.insert(reference.clone()) {
            return Err(vec![format!(
                "ChildObjects/{}.{} is duplicated",
                reference.kind, reference.name
            )]);
        }
        references.push(reference);
    }
    Ok(references)
}
fn elements(e: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    e.children().iter().filter_map(|n| {
        if let XmlNode::Element(e) = n {
            Some(e)
        } else {
            None
        }
    })
}
fn one<'a>(e: &'a XmlElement, name: &str) -> Result<&'a XmlElement, Vec<String>> {
    let found = elements(e)
        .filter(|e| e.name().raw() == name)
        .collect::<Vec<_>>();
    match found.as_slice() {
        [e] => Ok(e),
        _ => Err(vec![name.into()]),
    }
}
fn configuration(d: &XmlDocument) -> Result<&XmlElement, Vec<String>> {
    match d.root().name().raw() {
        "Configuration" => Ok(d.root()),
        "MetaDataObject" => one(d.root(), "Configuration"),
        _ => Err(vec!["Configuration envelope".into()]),
    }
}
fn version(p: &XmlElement) -> Result<Option<String>, Vec<String>> {
    let found = elements(p)
        .filter(|e| e.name().raw() == "Version")
        .collect::<Vec<_>>();
    let e = match found.as_slice() {
        [] => return Ok(None),
        [e] => e,
        _ => return Err(vec!["Properties/Version".into()]),
    };
    if !e.attributes().is_empty() || e.children().iter().any(|n| !matches!(n, XmlNode::Text(_))) {
        return Err(vec!["Properties/Version".into()]);
    }
    Ok(Some(
        e.children()
            .iter()
            .filter_map(|n| {
                if let XmlNode::Text(t) = n {
                    Some(t.value())
                } else {
                    None
                }
            })
            .collect(),
    ))
}
fn valid_version(value: &str) -> bool {
    value.split('.').count() >= 2
        && value
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}
fn placeholder(name: &str) -> XmlNode {
    XmlNode::Element(XmlElement::new(
        QName::new(name).expect("static policy element name"),
    ))
}
fn mask_properties(properties: &XmlElement, edit_details: bool) -> XmlElement {
    let mut children = properties
        .children()
        .iter()
        .map(|node| match node {
            XmlNode::Element(element) if element.name().raw() == "Version" => {
                placeholder("Version")
            }
            XmlNode::Element(element)
                if edit_details && element.name().raw() == "DetailedInformation" =>
            {
                placeholder("DetailedInformation")
            }
            _ => node.clone(),
        })
        .collect::<Vec<_>>();

    // The native export puts ObjectBelonging first. EDT places it immediately
    // after ConfigurationExtensionPurpose. Keep the node and its value intact.
    let edt_position = children
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match node {
            XmlNode::Element(element) => Some((index, element)),
            _ => None,
        })
        .skip_while(|(_, element)| element.name().raw() != "ConfigurationExtensionPurpose")
        .nth(1)
        .filter(|(_, element)| {
            element.name().raw() == "ObjectBelonging"
                && element.attributes().is_empty()
                && matches!(element.children(), [XmlNode::Text(_)])
        })
        .map(|(index, _)| index);
    if let Some(index) = edt_position {
        let belonging = children.remove(index);
        children.insert(0, belonging);
    }
    properties.with_children(children)
}
fn mask_collections(collections: &XmlElement, allowed: &impl Fn(&str) -> bool) -> XmlElement {
    let mut children = collections
        .children()
        .iter()
        .filter(|node| {
            !matches!(node, XmlNode::Element(element)
            if allowed(element.name().raw()) && element.attributes().is_empty()
                && element.children().iter().all(|child| matches!(child, XmlNode::Text(_))))
        })
        .cloned()
        .collect::<Vec<_>>();
    // Retain an element-only container even when every allowed list was
    // removed, so indentation is never mistaken for scalar text.
    children.push(placeholder("ComparedCollections"));
    collections.with_children(children)
}
fn mask(
    configuration: &XmlElement,
    allowed: &impl Fn(&str) -> bool,
    edit_details: bool,
) -> XmlElement {
    let children = configuration
        .children()
        .iter()
        .map(|node| match node {
            XmlNode::Element(element) if element.name().raw() == "Properties" => {
                XmlNode::Element(mask_properties(element, edit_details))
            }
            XmlNode::Element(element) if element.name().raw() == "ChildObjects" => {
                XmlNode::Element(mask_collections(element, allowed))
            }
            _ => node.clone(),
        })
        .collect();
    configuration.with_children(children)
}
fn masked_document(
    d: &XmlDocument,
    allowed: &impl Fn(&str) -> bool,
    edit_details: bool,
) -> XmlDocument {
    if d.root().name().raw() == "Configuration" {
        return d.with_root(mask(d.root(), allowed, edit_details));
    }
    d.with_root(
        d.root().with_children(
            d.root()
                .children()
                .iter()
                .map(|n| match n {
                    XmlNode::Element(e) if e.name().raw() == "Configuration" => {
                        XmlNode::Element(mask(e, allowed, edit_details))
                    }
                    _ => n.clone(),
                })
                .collect(),
        ),
    )
}

fn localized_details(
    doc: &XmlDocument,
    config: &XmlElement,
    properties: &XmlElement,
) -> Option<Vec<(String, String)>> {
    fn container(element: &XmlElement) -> bool {
        element.attributes().is_empty()
            && element.children().iter().all(|node| match node {
                XmlNode::Element(_) => true,
                XmlNode::Text(text) => text.value().trim().is_empty(),
                _ => false,
            })
    }

    fn value(element: &XmlElement, name: &str) -> Option<String> {
        if element.name().raw() != name || !element.attributes().is_empty() {
            return None;
        }
        match element.children() {
            [] => Some(String::new()),
            [XmlNode::Text(text)] => Some(text.value().to_owned()),
            _ => None,
        }
    }

    let property = one(properties, "DetailedInformation").ok()?;
    let namespace = [properties, config, doc.root()]
        .into_iter()
        .find_map(|element| {
            element
                .attributes()
                .iter()
                .find_map(|attr| match attr.kind() {
                    AttributeKind::Namespace(Some(prefix)) if prefix == "v8" => Some(attr.value()),
                    _ => None,
                })
        });
    if namespace != Some("http://v8.1c.ru/8.1/data/core") || !container(property) {
        return None;
    }
    let mut languages = BTreeSet::new();
    elements(property)
        .map(|item| {
            if item.name().raw() != "v8:item" || !container(item) {
                return None;
            }
            let mut fields = elements(item);
            let language = value(fields.next()?, "v8:lang")?;
            let content = value(fields.next()?, "v8:content")?;
            if fields.next().is_some() || !languages.insert(language.clone()) {
                return None;
            }
            Some((language, content))
        })
        .collect()
}

fn without_extended_default_roles(document: &XmlDocument) -> Option<XmlDocument> {
    let config = configuration(document).ok()?;
    let info = one(config, "InternalInfo").ok()?;
    let roles = one(one(config, "Properties").ok()?, "DefaultRoles").ok()?;
    let readable_namespace = [info, config, document.root()]
        .into_iter()
        .find_map(|scope| {
            scope
                .attributes()
                .iter()
                .find_map(|attribute| match attribute.kind() {
                    AttributeKind::Namespace(Some(prefix)) if prefix == "xr" => {
                        Some(attribute.value())
                    }
                    _ => None,
                })
        });
    if readable_namespace != Some("http://v8.1c.ru/8.3/xcf/readable")
        || !roles.attributes().is_empty()
        || info.children().iter().any(|node| match node {
            XmlNode::Element(_) => false,
            XmlNode::Text(text) => !text.value().trim().is_empty(),
            _ => true,
        })
    {
        return None;
    }
    let markers = elements(info)
        .filter(|child| child.name().raw() == "xr:PropertyState")
        .filter(|state| {
            elements(state).any(|property| {
                property.name().raw() == "xr:Property"
                    && matches!(property.children(), [XmlNode::Text(value)] if value.value() == "DefaultRoles")
            })
        })
        .collect::<Vec<_>>();
    let [marker] = markers.as_slice() else {
        return None;
    };
    let plain = elements(marker).collect::<Vec<_>>();
    let [property, state] = plain.as_slice() else {
        return None;
    };
    if !marker.attributes().is_empty()
        || !property.attributes().is_empty()
        || !state.attributes().is_empty()
        || marker.children().iter().any(|node| match node {
            XmlNode::Text(text) => !text.value().trim().is_empty(),
            XmlNode::Element(_) => false,
            _ => true,
        })
        || property.name().raw() != "xr:Property"
        || state.name().raw() != "xr:State"
        || !matches!(state.children(), [XmlNode::Text(value)] if value.value() == "Extended")
    {
        return None;
    }
    let xml_info = info.with_children(
        info.children()
            .iter()
            .filter(
                |node| !matches!(node, XmlNode::Element(element) if std::ptr::eq(element, *marker)),
            )
            .cloned()
            .collect(),
    );
    // Keep an explicit empty container when the selected marker was its only entry.
    let xml_info = if elements(&xml_info).next().is_none() {
        info.with_children(Vec::new())
    } else {
        xml_info
    };
    let xml_config = config.with_children(
        config
            .children()
            .iter()
            .map(|node| match node {
                XmlNode::Element(element) if std::ptr::eq(element, info) => {
                    XmlNode::Element(xml_info.clone())
                }
                _ => node.clone(),
            })
            .collect(),
    );
    let root = if std::ptr::eq(document.root(), config) {
        xml_config
    } else {
        document.root().with_children(
            document
                .root()
                .children()
                .iter()
                .map(|node| match node {
                    XmlNode::Element(element) if std::ptr::eq(element, config) => {
                        XmlNode::Element(xml_config.clone())
                    }
                    _ => node.clone(),
                })
                .collect(),
        )
    };
    Some(document.with_root(root))
}

/// Compare complete roots after masking only Version, measured description
/// edits and caller-admitted child collections. Membership deltas are proposals: callers must prove
/// their descriptor counterparts, and the compiled image must reproduce the
/// requested order. Errors name changed properties or malformed references.
pub fn extension_root_edit(
    active: &[u8],
    edited: &[u8],
    allowed: impl Fn(&str) -> bool,
) -> Result<ExtensionRootEdit, Vec<String>> {
    compare_roots(active, edited, allowed, false)
}

/// The caller has separately proved that the native root stores DefaultRoles as Extended.
/// EDT writes an explicit marker for that state; only this marker can be omitted in comparison.
pub fn extension_root_edit_with_extended_default_roles(
    active: &[u8],
    edited: &[u8],
    allowed: impl Fn(&str) -> bool,
) -> Result<ExtensionRootEdit, Vec<String>> {
    compare_roots(active, edited, allowed, true)
}

fn compare_roots(
    active: &[u8],
    edited: &[u8],
    allowed: impl Fn(&str) -> bool,
    native_roles_extended: bool,
) -> Result<ExtensionRootEdit, Vec<String>> {
    let parse =
        |s| XmlReader::from_slice(s).map_err(|e| vec![format!("invalid Configuration.xml: {e}")]);
    let (a, b) = (parse(active)?, parse(edited)?);
    let (x, y) = (configuration(&a)?, configuration(&b)?);
    let (xp, yp) = (one(x, "Properties")?, one(y, "Properties")?);
    let old_children = references(x)?;
    let new_children = references(y)?;
    let (old, new) = (version(xp)?, version(yp)?);
    let version = if old == new {
        None
    } else {
        let (Some(old), Some(new)) = (old, new) else {
            return Err(vec!["Properties/Version".into()]);
        };
        if !valid_version(&old)
            || !valid_version(&new)
            || old.split('.').count() != new.split('.').count()
        {
            return Err(vec!["Properties/Version".into()]);
        }
        Some((old, new))
    };
    let detailed_information = match (localized_details(&a, x, xp), localized_details(&b, y, yp)) {
        (Some(before), Some(after))
            if before != after
                && before
                    .iter()
                    .map(|item| &item.0)
                    .eq(after.iter().map(|item| &item.0)) =>
        {
            Some(DetailedInformationEdit { before, after })
        }
        _ => None,
    };
    let edit_details = detailed_information.is_some();
    let comparison_edited = if native_roles_extended
        && one(xp, "DefaultRoles").is_ok_and(|active_roles| {
            one(yp, "DefaultRoles").is_ok_and(|roles| source_elements_equal(active_roles, roles))
        }) {
        without_extended_default_roles(&b)
    } else {
        None
    };
    if documents_equal(
        &masked_document(&a, &allowed, edit_details),
        &masked_document(
            comparison_edited.as_ref().unwrap_or(&b),
            &allowed,
            edit_details,
        ),
    ) {
        let before = old_children.iter().collect::<BTreeSet<_>>();
        let after = new_children.iter().collect::<BTreeSet<_>>();
        return Ok(ExtensionRootEdit {
            version,
            detailed_information,
            retained_children: old_children
                .iter()
                .filter(|child| after.contains(child))
                .cloned()
                .collect(),
            added_children: new_children
                .iter()
                .filter(|child| !before.contains(child))
                .cloned()
                .collect(),
            removed_children: old_children
                .iter()
                .filter(|child| !after.contains(child))
                .cloned()
                .collect(),
        });
    }
    let mut changed = Vec::new();
    let names = elements(xp)
        .chain(elements(yp))
        .map(|e| e.name().raw())
        .filter(|n| *n != "Version" && !(edit_details && *n == "DetailedInformation"))
        .collect::<BTreeSet<_>>();
    for name in names {
        let a = elements(xp)
            .filter(|e| e.name().raw() == name)
            .collect::<Vec<_>>();
        let b = elements(yp)
            .filter(|e| e.name().raw() == name)
            .collect::<Vec<_>>();
        if a.len() != b.len()
            || !a
                .into_iter()
                .zip(b)
                .all(|(a, b)| source_elements_equal(a, b))
        {
            changed.push(format!("Properties/{name}"));
        }
    }
    if changed.is_empty() {
        changed.push("Configuration identity, envelope or ChildObjects".into());
    }
    Err(changed)
}
/// Compare complete extension roots with unchanged Version and child order,
/// accepting the native and EDT placements of ObjectBelonging.
pub fn equivalent_extension_root_layout(active: &[u8], edited: &[u8]) -> bool {
    extension_root_edit(active, edited, |_| false)
        .is_ok_and(|edit| edit.version.is_none() && edit.detailed_information.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_role_marker_needs_native_proof_and_an_unchanged_role_list() {
        let native = r#"<Configuration xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" uuid="root"><InternalInfo/><Properties><DefaultRoles><xr:Item>Role.Users</xr:Item></DefaultRoles></Properties><ChildObjects/></Configuration>"#;
        let marker = "<xr:PropertyState><xr:Property>DefaultRoles</xr:Property><xr:State>Extended</xr:State></xr:PropertyState>";
        let edt = native.replace(
            "<InternalInfo/>",
            &format!("<InternalInfo>\n{marker}\n</InternalInfo>"),
        );
        assert!(!equivalent_extension_root_layout(
            native.as_bytes(),
            edt.as_bytes()
        ));
        extension_root_edit_with_extended_default_roles(native.as_bytes(), edt.as_bytes(), |_| {
            false
        })
        .unwrap();
        for changed in [
            edt.replace("Role.Users", "Role.Other"),
            edt.replace(">Extended<", ">Checked<"),
            edt.replace(marker, &format!("{marker}{marker}")),
            edt.replace(
                "<xr:PropertyState>",
                "<xr:PropertyState xmlns:xr='urn:other'>",
            ),
        ] {
            assert!(
                extension_root_edit_with_extended_default_roles(
                    native.as_bytes(),
                    changed.as_bytes(),
                    |_| false
                )
                .is_err()
            );
        }
    }

    #[test]
    fn extension_root_admits_a_changed_detail_in_an_existing_language() {
        let active = br#"<Configuration xmlns:v8="http://v8.1c.ru/8.1/data/core" uuid="root"><Properties><Name>Example</Name><DetailedInformation><v8:item><v8:lang>en</v8:lang><v8:content>Version 3</v8:content></v8:item><v8:item><v8:lang>ro</v8:lang><v8:content>Example</v8:content></v8:item></DetailedInformation></Properties><ChildObjects/></Configuration>"#;
        let active_text = std::str::from_utf8(active).unwrap();
        let next = active_text.replace("Version 3", "Version 5");
        extension_root_edit(active, next.as_bytes(), |_| false).unwrap();
        assert!(!equivalent_extension_root_layout(active, next.as_bytes()));
        for rejected in [
            next.replace(">ro<", ">en<"),
            next.replace(">ro<", ">ru<"),
            next.replace("<v8:item>", "<v8:item xmlns:v8='urn:other'>"),
            next.replace("<v8:content>", "<v8:content xml:space='preserve'>"),
            next.replace("<Name>Example</Name>", "<Name>Other</Name>"),
        ] {
            assert!(extension_root_edit(active, rejected.as_bytes(), |_| false).is_err());
        }
    }
    #[test]
    fn edt_object_belonging_layout_allows_version_and_common_module_additions() {
        let active = br#"<MetaDataObject version="2.20"><Configuration uuid="root"><Properties>
            <ObjectBelonging>Adopted</ObjectBelonging><Name>Example</Name>
            <ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose><Version>1.2.0.4</Version>
            </Properties><ChildObjects><CommonModule>Existing</CommonModule></ChildObjects>
            </Configuration></MetaDataObject>"#;
        let edt = r#"<MetaDataObject version="2.20"><Configuration uuid="root"><Properties>
            <Name>Example</Name><ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>
            <ObjectBelonging>Adopted</ObjectBelonging><Version>1.2.0.5</Version>
            </Properties><ChildObjects><CommonModule>Existing</CommonModule><CommonModule>Added</CommonModule></ChildObjects>
            </Configuration></MetaDataObject>"#;

        let edit = extension_root_edit(active, edt.as_bytes(), |kind| kind == "CommonModule")
            .expect("EDT writes ObjectBelonging after ConfigurationExtensionPurpose");
        assert_eq!(edit.version, Some(("1.2.0.4".into(), "1.2.0.5".into())));
        assert_eq!(
            edit.added_children,
            vec![RootChildReference {
                kind: "CommonModule".into(),
                name: "Added".into()
            }]
        );
        assert!(edit.removed_children.is_empty());

        let matching = edt
            .replace("1.2.0.5", "1.2.0.4")
            .replace("<CommonModule>Added</CommonModule>", "");
        assert!(equivalent_extension_root_layout(
            active,
            matching.as_bytes()
        ));
        assert!(!equivalent_extension_root_layout(active, edt.as_bytes()));
        let reversed = edt.replace(
            "<CommonModule>Existing</CommonModule><CommonModule>Added</CommonModule>",
            "<CommonModule>Added</CommonModule><CommonModule>Existing</CommonModule>",
        );
        assert!(!equivalent_extension_root_layout(
            edt.as_bytes(),
            reversed.as_bytes()
        ));
        assert!(!equivalent_extension_root_layout(
            active,
            matching
                .replace("uuid=\"root\"", "uuid=\"other\"")
                .as_bytes()
        ));

        let changed_owner = edt.replace(">Adopted<", ">Own<");
        assert_eq!(
            extension_root_edit(active, changed_owner.as_bytes(), |_| true).unwrap_err(),
            vec!["Properties/ObjectBelonging"]
        );
        let changed_purpose = edt.replace(">Customization<", ">AddOn<");
        assert_eq!(
            extension_root_edit(active, changed_purpose.as_bytes(), |_| true).unwrap_err(),
            vec!["Properties/ConfigurationExtensionPurpose"]
        );
    }

    #[test]
    fn formatted_version_and_child_collection_compose_without_masking_properties() {
        let a = "<Configuration uuid='root'><Properties><Comment> keep </Comment><Version>1.2.0.4</Version></Properties><ChildObjects/></Configuration>";
        let b = "<Configuration uuid=\"root\">\n  <Properties><Comment> keep </Comment><Version>1.2.0.5</Version></Properties>\n  <ChildObjects><CommonModule>Added</CommonModule></ChildObjects>\n</Configuration>";
        assert_eq!(
            extension_root_edit(a.as_bytes(), b.as_bytes(), |n| n == "CommonModule")
                .unwrap()
                .version,
            Some(("1.2.0.4".into(), "1.2.0.5".into()))
        );
        assert_eq!(
            extension_root_edit(a.as_bytes(), b.replace(" keep ", "keep").as_bytes(), |n| n
                == "CommonModule")
            .unwrap_err(),
            vec!["Properties/Comment"]
        );
        assert!(extension_root_edit(a.as_bytes(), b.as_bytes(), |_| false).is_err());
        assert!(
            extension_root_edit(
                a.as_bytes(),
                b.replace("uuid=\"root\"", "uuid=\"changed\"").as_bytes(),
                |_| true
            )
            .is_err()
        );
        assert!(
            extension_root_edit(
                a.as_bytes(),
                b.replace("1.2.0.5", " 1.2.0.5").as_bytes(),
                |_| true
            )
            .is_err()
        );
    }
}
