//! Semantic admission of extension root edits; it grants no SQL permission.
use crate::source_comparison::{documents_equal, source_elements_equal};
use crate::{AttributeKind, QName, XmlDocument, XmlElement, XmlNode, XmlReader};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RootChildReference {
    pub kind: String,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultRolesEdit {
    pub old: Option<Vec<String>>,
    pub new: Option<Vec<String>>,
}
/// One `(lang, content)` entry of a 1C `v8:LocalStringType` property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalizedItem {
    pub lang: String,
    pub content: String,
}
/// Transition of a localized string property (`Synonym`, `BriefInformation`,
/// `DetailedInformation`). Absent and empty elements decode as empty lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalizedStringEdit {
    pub old: Vec<LocalizedItem>,
    pub new: Vec<LocalizedItem>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct ExtensionRootEdit {
    pub version: Option<(String, String)>,
    pub default_roles: Option<DefaultRolesEdit>,
    pub synonym: Option<LocalizedStringEdit>,
    pub comment: Option<(String, String)>,
    pub brief_information: Option<LocalizedStringEdit>,
    pub detailed_information: Option<LocalizedStringEdit>,
    pub retained_children: Vec<RootChildReference>,
    pub added_children: Vec<RootChildReference>,
    pub removed_children: Vec<RootChildReference>,
}

impl ExtensionRootEdit {
    /// Whether any root scalar/text/localized/default-roles property changed.
    #[must_use]
    pub const fn has_property_edits(&self) -> bool {
        self.version.is_some()
            || self.default_roles.is_some()
            || self.synonym.is_some()
            || self.comment.is_some()
            || self.brief_information.is_some()
            || self.detailed_information.is_some()
    }

    /// Whether any of the text/localized root properties changed.
    #[must_use]
    pub const fn has_text_property_edits(&self) -> bool {
        self.synonym.is_some()
            || self.comment.is_some()
            || self.brief_information.is_some()
            || self.detailed_information.is_some()
    }
}
/// Reads a configuration's declared root membership in source order.
pub fn configuration_child_references(xml: &[u8]) -> Result<Vec<RootChildReference>, Vec<String>> {
    let document = XmlReader::from_slice(xml).map_err(|error| vec![error.to_string()])?;
    let configuration = configuration(&document)?;
    if let Some(invalid) =
        elements(one(configuration, "ChildObjects")?).find(|element| !is_scalar_reference(element))
    {
        return Err(vec![format!(
            "ChildObjects/{} is not a scalar reference",
            invalid.name().raw()
        )]);
    }
    references(configuration)
}

fn is_scalar_reference(element: &XmlElement) -> bool {
    element
        .children()
        .iter()
        .all(|node| matches!(node, XmlNode::Text(_) | XmlNode::Comment(_)))
}

fn references(configuration: &XmlElement) -> Result<Vec<RootChildReference>, Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut references = Vec::new();
    for element in elements(one(configuration, "ChildObjects")?) {
        if !is_scalar_reference(element) {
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
fn default_roles(p: &XmlElement) -> Result<Option<Vec<String>>, Vec<String>> {
    let found = elements(p)
        .filter(|e| e.name().raw() == "DefaultRoles")
        .collect::<Vec<_>>();
    let e = match found.as_slice() {
        [] => return Ok(None),
        [e] => e,
        _ => return Err(vec!["Properties/DefaultRoles".into()]),
    };
    if !e.attributes().is_empty() {
        return Err(vec!["Properties/DefaultRoles".into()]);
    }
    let mut roles = Vec::new();
    let mut seen = BTreeSet::new();
    for node in e.children() {
        match node {
            XmlNode::Text(text) if text.value().trim().is_empty() => continue,
            XmlNode::Element(item) => {
                if item.name().local() != "Item" {
                    return Err(vec!["Properties/DefaultRoles".into()]);
                }
                let mut ordinary_type = None;
                for attr in item.attributes() {
                    if let AttributeKind::Ordinary(name) = attr.kind() {
                        if name.local() == "type" && ordinary_type.is_none() {
                            ordinary_type = Some(attr.value());
                        } else {
                            return Err(vec!["Properties/DefaultRoles".into()]);
                        }
                    }
                }
                if !ordinary_type.is_some_and(|value| {
                    value == "xr:MDObjectRef" || value.ends_with(":MDObjectRef")
                }) {
                    return Err(vec!["Properties/DefaultRoles".into()]);
                }
                if item
                    .children()
                    .iter()
                    .any(|child| !matches!(child, XmlNode::Text(_)))
                {
                    return Err(vec!["Properties/DefaultRoles".into()]);
                }
                let role: String = item
                    .children()
                    .iter()
                    .filter_map(|child| match child {
                        XmlNode::Text(text) => Some(text.value()),
                        _ => None,
                    })
                    .collect();
                let Some(name) = role.strip_prefix("Role.") else {
                    return Err(vec!["Properties/DefaultRoles".into()]);
                };
                if name.is_empty()
                    || name.contains(['/', '\\', ':', '.'])
                    || name.chars().any(char::is_whitespace)
                    || !seen.insert(role.clone())
                {
                    return Err(vec!["Properties/DefaultRoles".into()]);
                }
                roles.push(role);
            }
            _ => return Err(vec!["Properties/DefaultRoles".into()]),
        }
    }
    Ok(Some(roles))
}
fn has_ordinary_attributes(element: &XmlElement) -> bool {
    element
        .attributes()
        .iter()
        .any(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)))
}
fn text_only(element: &XmlElement, prop: &str) -> Result<String, Vec<String>> {
    if has_ordinary_attributes(element)
        || element
            .children()
            .iter()
            .any(|node| !matches!(node, XmlNode::Text(_)))
    {
        return Err(vec![format!("Properties/{prop}")]);
    }
    Ok(element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Text(text) => Some(text.value()),
            _ => None,
        })
        .collect())
}
fn comment_property(p: &XmlElement) -> Result<String, Vec<String>> {
    let found = elements(p)
        .filter(|e| e.name().raw() == "Comment")
        .collect::<Vec<_>>();
    match found.as_slice() {
        [] => Ok(String::new()),
        [e] => text_only(e, "Comment"),
        _ => Err(vec!["Properties/Comment".into()]),
    }
}
fn localized_property(p: &XmlElement, prop: &str) -> Result<Vec<LocalizedItem>, Vec<String>> {
    let found = elements(p)
        .filter(|e| e.name().raw() == prop)
        .collect::<Vec<_>>();
    let e = match found.as_slice() {
        [] => return Ok(Vec::new()),
        [e] => e,
        _ => return Err(vec![format!("Properties/{prop}")]),
    };
    if has_ordinary_attributes(e) {
        return Err(vec![format!("Properties/{prop}")]);
    }
    let mut items = Vec::new();
    let mut seen_langs = BTreeSet::new();
    for node in e.children() {
        match node {
            XmlNode::Text(text) if text.value().trim().is_empty() => continue,
            XmlNode::Element(item) if item.name().local() == "item" => {
                if has_ordinary_attributes(item) {
                    return Err(vec![format!("Properties/{prop}")]);
                }
                let mut lang = None;
                let mut content = None;
                for child in item.children() {
                    match child {
                        XmlNode::Text(text) if text.value().trim().is_empty() => continue,
                        XmlNode::Element(field) if field.name().local() == "lang" => {
                            if lang.is_some() {
                                return Err(vec![format!("Properties/{prop}")]);
                            }
                            lang = Some(text_only(field, prop)?);
                        }
                        XmlNode::Element(field) if field.name().local() == "content" => {
                            if content.is_some() {
                                return Err(vec![format!("Properties/{prop}")]);
                            }
                            content = Some(text_only(field, prop)?);
                        }
                        _ => return Err(vec![format!("Properties/{prop}")]),
                    }
                }
                let (Some(lang), Some(content)) = (lang, content) else {
                    return Err(vec![format!("Properties/{prop}")]);
                };
                if !seen_langs.insert(lang.clone()) {
                    return Err(vec![format!("Properties/{prop}")]);
                }
                items.push(LocalizedItem { lang, content });
            }
            _ => return Err(vec![format!("Properties/{prop}")]),
        }
    }
    Ok(items)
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
fn mask_properties(properties: &XmlElement) -> XmlElement {
    let children = properties
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Element(element) if element.name().raw() == "Version" => {
                Some(placeholder("Version"))
            }
            XmlNode::Element(element)
                if matches!(
                    element.name().raw(),
                    "DefaultRoles"
                        | "Synonym"
                        | "Comment"
                        | "BriefInformation"
                        | "DetailedInformation"
                ) =>
            {
                None
            }
            _ => Some(node.clone()),
        })
        .collect();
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
fn mask(configuration: &XmlElement, allowed: &impl Fn(&str) -> bool) -> XmlElement {
    let children = configuration
        .children()
        .iter()
        .map(|node| match node {
            XmlNode::Element(element) if element.name().raw() == "Properties" => {
                XmlNode::Element(mask_properties(element))
            }
            XmlNode::Element(element) if element.name().raw() == "ChildObjects" => {
                XmlNode::Element(mask_collections(element, allowed))
            }
            _ => node.clone(),
        })
        .collect();
    configuration.with_children(children)
}
fn masked_document(d: &XmlDocument, allowed: &impl Fn(&str) -> bool) -> XmlDocument {
    if d.root().name().raw() == "Configuration" {
        return d.with_root(mask(d.root(), allowed));
    }
    d.with_root(
        d.root().with_children(
            d.root()
                .children()
                .iter()
                .map(|n| match n {
                    XmlNode::Element(e) if e.name().raw() == "Configuration" => {
                        XmlNode::Element(mask(e, allowed))
                    }
                    _ => n.clone(),
                })
                .collect(),
        ),
    )
}
/// Compare complete roots after masking only Version and caller-admitted
/// child collections. Membership deltas are proposals: callers must prove
/// their descriptor counterparts, and the compiled image must reproduce the
/// requested order. Errors name changed properties or malformed references.
pub fn extension_root_edit(
    active: &[u8],
    edited: &[u8],
    allowed: impl Fn(&str) -> bool,
) -> Result<ExtensionRootEdit, Vec<String>> {
    extension_root_edit_with_version(active, edited, allowed, |old, new| {
        valid_version(old) && valid_version(new) && old.split('.').count() == new.split('.').count()
    })
}

/// Complete independently rendered source graph admission. The caller still
/// owns the exact typed storage patch and roundtrip proof, rather than the old
/// positional numeric-version patch contract.
pub fn compiled_extension_root_edit(
    active: &[u8],
    edited: &[u8],
    allowed: impl Fn(&str) -> bool,
) -> Result<ExtensionRootEdit, Vec<String>> {
    extension_root_edit_with_version(active, edited, allowed, |_, _| true)
}

fn extension_root_edit_with_version(
    active: &[u8],
    edited: &[u8],
    allowed: impl Fn(&str) -> bool,
    version_transition: impl Fn(&str, &str) -> bool,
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
        if !version_transition(&old, &new) {
            return Err(vec!["Properties/Version".into()]);
        }
        Some((old, new))
    };
    let (old_roles, new_roles) = (default_roles(xp)?, default_roles(yp)?);
    let default_roles = if old_roles == new_roles {
        None
    } else {
        Some(DefaultRolesEdit {
            old: old_roles,
            new: new_roles,
        })
    };
    let (old_synonym, new_synonym) = (
        localized_property(xp, "Synonym")?,
        localized_property(yp, "Synonym")?,
    );
    let synonym = (old_synonym != new_synonym).then_some(LocalizedStringEdit {
        old: old_synonym,
        new: new_synonym,
    });
    let (old_comment, new_comment) = (comment_property(xp)?, comment_property(yp)?);
    let comment = (old_comment != new_comment).then_some((old_comment, new_comment));
    let (old_brief, new_brief) = (
        localized_property(xp, "BriefInformation")?,
        localized_property(yp, "BriefInformation")?,
    );
    let brief_information = (old_brief != new_brief).then_some(LocalizedStringEdit {
        old: old_brief,
        new: new_brief,
    });
    let (old_detailed, new_detailed) = (
        localized_property(xp, "DetailedInformation")?,
        localized_property(yp, "DetailedInformation")?,
    );
    let detailed_information = (old_detailed != new_detailed).then_some(LocalizedStringEdit {
        old: old_detailed,
        new: new_detailed,
    });
    if documents_equal(
        &masked_document(&a, &allowed),
        &masked_document(&b, &allowed),
    ) {
        let before = old_children.iter().collect::<BTreeSet<_>>();
        let after = new_children.iter().collect::<BTreeSet<_>>();
        return Ok(ExtensionRootEdit {
            version,
            default_roles,
            synonym,
            comment,
            brief_information,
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
        .filter(|n| {
            !matches!(
                *n,
                "Version"
                    | "DefaultRoles"
                    | "Synonym"
                    | "Comment"
                    | "BriefInformation"
                    | "DetailedInformation"
            )
        })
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
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_membership_reads_adjacent_references_in_order() {
        let references = configuration_child_references(
            b"<MetaDataObject><Configuration><ChildObjects><Role>A<!-- note --></Role><Role>B</Role><CommonForm>C</CommonForm></ChildObjects></Configuration></MetaDataObject>",
        )
        .unwrap();
        assert_eq!(
            references
                .into_iter()
                .map(|child| (child.kind, child.name))
                .collect::<Vec<_>>(),
            [
                ("Role".to_owned(), "A".to_owned()),
                ("Role".to_owned(), "B".to_owned()),
                ("CommonForm".to_owned(), "C".to_owned()),
            ],
        );
        assert!(configuration_child_references(
            b"<Configuration><ChildObjects><Role>A<Unexpected/></Role><Role>B</Role></ChildObjects></Configuration>",
        ).is_err());
    }

    #[test]
    fn complete_verified_root_admits_only_the_scalar_version_edit() {
        let original = r#"<MetaDataObject><Configuration uuid="root"><Properties><Name>Ext</Name><Version/><Unknown>keep</Unknown></Properties><ChildObjects/></Configuration></MetaDataObject>"#;
        let updated = original.replace("<Version/>", "<Version>1.0.903</Version>");
        assert!(extension_root_edit(original.as_bytes(), updated.as_bytes(), |_| false).is_err());
        let edit = compiled_extension_root_edit(original.as_bytes(), updated.as_bytes(), |_| false)
            .unwrap();
        assert_eq!(edit.version, Some((String::new(), "1.0.903".into())));
        for invalid in [
            updated.replace("keep", "changed"),
            updated.replace("<Version>", "<Version hidden=\"1\">"),
            updated.replace("1.0.903", "<Nested/>"),
            updated.replace("uuid=\"root\"", "uuid=\"other\""),
        ] {
            assert!(
                compiled_extension_root_edit(original.as_bytes(), invalid.as_bytes(), |_| false)
                    .is_err()
            );
        }
    }
    #[test]
    fn formatted_version_and_child_collection_compose_without_masking_properties() {
        let a = "<Configuration uuid='root'><Properties><Vendor> keep </Vendor><Comment> note </Comment><Version>1.2.0.4</Version></Properties><ChildObjects/></Configuration>";
        let b = "<Configuration uuid=\"root\">\n  <Properties><Vendor> keep </Vendor><Comment> note </Comment><Version>1.2.0.5</Version></Properties>\n  <ChildObjects><CommonModule>Added</CommonModule></ChildObjects>\n</Configuration>";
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
            vec!["Properties/Vendor"]
        );
        let comment_edit = extension_root_edit(
            a.as_bytes(),
            b.replace(" note ", "updated").as_bytes(),
            |n| n == "CommonModule",
        )
        .unwrap();
        assert_eq!(
            comment_edit.comment,
            Some((" note ".into(), "updated".into()))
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

    #[test]
    fn default_roles_transitions_are_admitted_and_validated() {
        let base = r#"<MetaDataObject xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><Configuration uuid="root"><Properties><Name>Ext</Name><Version>1.0.0.0</Version></Properties><ChildObjects><Role>Basic</Role><Role>Admin</Role></ChildObjects></Configuration></MetaDataObject>"#;
        let empty = base.replace("<Version>", "<DefaultRoles/><Version>");
        let populated = base.replace(
            "<Version>",
            "<DefaultRoles><xr:Item xsi:type=\"xr:MDObjectRef\">Role.Basic</xr:Item><xr:Item xsi:type=\"xr:MDObjectRef\">Role.Admin</xr:Item></DefaultRoles><Version>",
        );

        let added_empty =
            extension_root_edit(base.as_bytes(), empty.as_bytes(), |_| false).unwrap();
        assert_eq!(
            added_empty.default_roles,
            Some(DefaultRolesEdit {
                old: None,
                new: Some(vec![]),
            })
        );

        let added_roles =
            extension_root_edit(empty.as_bytes(), populated.as_bytes(), |_| false).unwrap();
        assert_eq!(
            added_roles.default_roles,
            Some(DefaultRolesEdit {
                old: Some(vec![]),
                new: Some(vec!["Role.Basic".into(), "Role.Admin".into()]),
            })
        );

        let removed =
            extension_root_edit(populated.as_bytes(), base.as_bytes(), |_| false).unwrap();
        assert_eq!(
            removed.default_roles,
            Some(DefaultRolesEdit {
                old: Some(vec!["Role.Basic".into(), "Role.Admin".into()]),
                new: None,
            })
        );

        for invalid in [
            base.replace(
                "<Version>",
                "<DefaultRoles><xr:Item xsi:type=\"xr:MDObjectRef\">Catalog.NotRole</xr:Item></DefaultRoles><Version>",
            ),
            base.replace(
                "<Version>",
                "<DefaultRoles><xr:Item xsi:type=\"xr:MDObjectRef\">Role.Basic</xr:Item><xr:Item xsi:type=\"xr:MDObjectRef\">Role.Basic</xr:Item></DefaultRoles><Version>",
            ),
            base.replace(
                "<Version>",
                "<DefaultRoles><xr:Item>Role.Basic</xr:Item></DefaultRoles><Version>",
            ),
            base.replace(
                "<Version>",
                "<DefaultRoles unexpected=\"1\"/> <Version>",
            ),
        ] {
            assert_eq!(
                extension_root_edit(base.as_bytes(), invalid.as_bytes(), |_| false).unwrap_err(),
                vec!["Properties/DefaultRoles"]
            );
        }
    }

    #[test]
    fn multilingual_and_comment_root_properties_admit_valid_and_reject_malformed() {
        let base = r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><Configuration uuid="root"><Properties><Name>Ext</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Old EN</v8:content></v8:item></Synonym><Comment/><BriefInformation/><DetailedInformation/><Version>1.0.0.1</Version></Properties><ChildObjects/></Configuration></MetaDataObject>"#;
        let updated = r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core"><Configuration uuid="root"><Properties><Name>Ext</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>New EN</v8:content></v8:item><v8:item><v8:lang>ro</v8:lang><v8:content>Nou RO</v8:content></v8:item><v8:item><v8:lang>ru</v8:lang><v8:content>Нов RU</v8:content></v8:item></Synonym><Comment>Updated note</Comment><BriefInformation><v8:item><v8:lang>en</v8:lang><v8:content>Brief</v8:content></v8:item></BriefInformation><DetailedInformation><v8:item><v8:lang>en</v8:lang><v8:content>Details</v8:content></v8:item></DetailedInformation><Version>1.0.0.1</Version></Properties><ChildObjects/></Configuration></MetaDataObject>"#;

        let edit = extension_root_edit(base.as_bytes(), updated.as_bytes(), |_| false).unwrap();
        assert!(edit.has_property_edits());
        assert!(edit.has_text_property_edits());
        assert_eq!(edit.version, None);
        assert_eq!(edit.comment, Some((String::new(), "Updated note".into())));
        assert_eq!(edit.synonym.as_ref().unwrap().new.len(), 3);
        assert_eq!(
            edit.brief_information.as_ref().unwrap().new,
            vec![LocalizedItem {
                lang: "en".into(),
                content: "Brief".into(),
            }]
        );
        assert_eq!(
            edit.detailed_information.as_ref().unwrap().new,
            vec![LocalizedItem {
                lang: "en".into(),
                content: "Details".into(),
            }]
        );

        // Absent element vs empty <DetailedInformation/> is a no-op.
        let without_detailed = base.replace("<DetailedInformation/>", "");
        let noop =
            extension_root_edit(base.as_bytes(), without_detailed.as_bytes(), |_| false).unwrap();
        assert!(!noop.has_property_edits());

        // Duplicate lang or unexpected nested element is rejected.
        let dup_lang = base.replace(
            "<DetailedInformation/>",
            "<DetailedInformation><v8:item><v8:lang>en</v8:lang><v8:content>A</v8:content></v8:item><v8:item><v8:lang>en</v8:lang><v8:content>B</v8:content></v8:item></DetailedInformation>",
        );
        assert_eq!(
            extension_root_edit(base.as_bytes(), dup_lang.as_bytes(), |_| false).unwrap_err(),
            vec!["Properties/DetailedInformation"]
        );
        let bad_synonym = base.replace(
            "<v8:content>Old EN</v8:content>",
            "<v8:content>Old EN</v8:content><v8:extra/>",
        );
        assert_eq!(
            extension_root_edit(base.as_bytes(), bad_synonym.as_bytes(), |_| false).unwrap_err(),
            vec!["Properties/Synonym"]
        );

        // Unused namespace declarations on property/item/text elements do not reject edits,
        // while ordinary attributes on those elements still do.
        let with_unused_ns = base
            .replace("<Version>1.0.0.1</Version>", "<Version>1.0.0.2</Version>")
            .replace("<Synonym>", "<Synonym xmlns:unused=\"urn:unused\">");
        let ns_edit =
            extension_root_edit(base.as_bytes(), with_unused_ns.as_bytes(), |_| false).unwrap();
        assert_eq!(ns_edit.version, Some(("1.0.0.1".into(), "1.0.0.2".into())));

        let with_ordinary_attr = base.replace("<Synonym>", "<Synonym extra=\"1\">");
        assert_eq!(
            extension_root_edit(base.as_bytes(), with_ordinary_attr.as_bytes(), |_| false)
                .unwrap_err(),
            vec!["Properties/Synonym"]
        );
    }
}
