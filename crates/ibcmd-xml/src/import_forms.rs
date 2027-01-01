//! Structural input canonicalizations performed by the native importer.
use std::collections::{BTreeMap, BTreeSet};

use ibcmd_core::source_policy::SourceOperationPolicy;

use crate::source_defaults::DroppedHandler;
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

#[derive(Clone, Copy)]
pub enum ImportDocument {
    Form,
    CommandInterface,
    Metadata,
}

pub(super) type Namespaces = BTreeMap<String, String>;
pub(super) type Undo = Vec<(String, Option<String>)>;

pub(super) fn enter(e: &XmlElement, ns: &mut Namespaces) -> Undo {
    e.attributes()
        .iter()
        .filter_map(|a| match a.kind() {
            AttributeKind::Namespace(prefix) => {
                let prefix = prefix.clone().unwrap_or_default();
                let old = ns.insert(prefix.clone(), a.value().to_owned());
                Some((prefix, old))
            }
            _ => None,
        })
        .collect()
}

pub(super) fn leave(undo: Undo, ns: &mut Namespaces) {
    for (prefix, old) in undo.into_iter().rev() {
        if let Some(old) = old {
            ns.insert(prefix, old);
        } else {
            ns.remove(&prefix);
        }
    }
}

fn uri<'a>(e: &'a XmlElement, ns: &'a Namespaces) -> &'a str {
    let prefix = e.name().prefix().unwrap_or_default();
    e.attributes()
        .iter()
        .find_map(|a| match a.kind() {
            AttributeKind::Namespace(p) if p.as_deref().unwrap_or_default() == prefix => {
                Some(a.value())
            }
            _ => None,
        })
        .or_else(|| ns.get(prefix).map(String::as_str))
        .unwrap_or_default()
}

fn attr<'a>(e: &'a XmlElement, key: &str) -> Option<&'a str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Ordinary(n) if n.raw() == key => Some(a.value()),
        _ => None,
    })
}

fn no_attributes(e: &XmlElement) -> bool {
    e.attributes()
        .iter()
        .all(|a| matches!(a.kind(), AttributeKind::Namespace(_)))
}

fn text(e: &XmlElement) -> Option<String> {
    e.children().iter().try_fold(String::new(), |mut s, n| {
        match n {
            XmlNode::Text(t) => s.push_str(t.value()),
            XmlNode::CData(t) => s.push_str(t.value()),
            _ => return None,
        }
        Some(s)
    })
}

fn blank(n: &XmlNode) -> bool {
    matches!(n, XmlNode::Text(t) if t.value().trim().is_empty())
}

fn transform(
    e: &XmlElement,
    mut children: Vec<XmlNode>,
    ns: &Namespaces,
    family: &str,
    kind: ImportDocument,
    changed: &mut bool,
    dropped: Option<&mut Vec<DroppedHandler>>,
) -> Option<XmlElement> {
    let named = |e: &XmlElement, name: &str| e.name().local() == name && uri(e, ns) == family;
    if uri(e, ns) != family {
        return Some(e.with_children(children));
    }
    let before = children.len();
    match (kind, e.name().local()) {
        (ImportDocument::CommandInterface, "GroupsOrder") => {
            children.retain(|n| {
                !matches!(n, XmlNode::Element(g)
                if named(g, "Group") && no_attributes(g)
                    && text(g).is_some_and(|s| ibcmd_schema::source_uuid_is_nil(&s)))
            });
            if children.len() != before && children.iter().all(blank) && no_attributes(e) {
                *changed = true;
                return None;
            }
        }
        (ImportDocument::Form, "UseAlways") => {
            let plain = children
                .iter()
                .filter_map(|n| match n {
                    XmlNode::Element(f) if named(f, "Field") && no_attributes(f) => text(f),
                    _ => None,
                })
                .filter(|s| !s.trim().starts_with('~'))
                .map(|s| s.trim().to_lowercase())
                .collect::<BTreeSet<_>>();
            children.retain(|n| {
                !matches!(n, XmlNode::Element(f)
                if named(f, "Field") && no_attributes(f) && text(f).is_some_and(|s|
                    s.trim().strip_prefix('~').is_some_and(|s|
                        plain.contains(&s.split('~').next().unwrap_or(s).trim().to_lowercase()))))
            });
        }
        (ImportDocument::Form, "Events") => {
            let Some(dropped) = dropped else {
                return Some(e.with_children(children));
            };
            let mut seen = BTreeSet::new();
            children.reverse();
            children.retain(|n| match n {
                XmlNode::Element(event)
                    if named(event, "Event") && text(event).is_some() && event.attributes().iter().all(|a| {
                        matches!(a.kind(), AttributeKind::Namespace(_))
                            || matches!(a.kind(), AttributeKind::Ordinary(n) if n.raw() == "name")
                    }) =>
                {
                    attr(event, "name").is_none_or(|name| {
                        if seen.insert(name.to_owned()) {
                            return true;
                        }
                        let handler = text(event).unwrap_or_default();
                        if !handler.trim().is_empty() {
                            dropped.push(DroppedHandler::Event {
                                event: name.to_owned(),
                                handler: handler.trim().to_owned(),
                            });
                        }
                        false
                    })
                }
                _ => true,
            });
            children.reverse();
        }
        (ImportDocument::Form, "Button") => {
            children.retain(|n| {
                !matches!(n, XmlNode::Element(c)
                if named(c, "BackColor") && no_attributes(c) && text(c).as_deref() == Some("auto"))
            });
        }
        (ImportDocument::Form, "Form") => {
            let mut attributes = BTreeMap::new();
            for n in &children {
                if let XmlNode::Element(list) = n
                    && named(list, "Attributes")
                {
                    let mut list_ns = ns.clone();
                    enter(list, &mut list_ns);
                    for n in list.children() {
                        if let XmlNode::Element(a) = n
                            && a.name().local() == "Attribute"
                            && uri(a, &list_ns) == family
                            && let (Some(id), Some(name)) = (attr(a, "id"), attr(a, "name"))
                        {
                            attributes.insert(id.to_owned(), name.to_owned());
                        }
                    }
                }
            }
            for n in &mut children {
                if let XmlNode::Element(reference) = n
                    && (named(reference, "ReportResult") || named(reference, "DetailsData"))
                    && reference.attributes().len() == 1
                    && attr(reference, "xsi:type") == Some("xs:decimal")
                    && (ns.get("xsi").map(String::as_str)
                        == Some("http://www.w3.org/2001/XMLSchema-instance")
                        || (family.is_empty() && !ns.contains_key("xsi")))
                    && (ns.get("xs").map(String::as_str)
                        == Some("http://www.w3.org/2001/XMLSchema")
                        || (family.is_empty() && !ns.contains_key("xs")))
                    && let Some(id) = text(reference)
                {
                    let id = id.trim();
                    *reference = XmlElement::with_parts(
                        reference.name().clone(),
                        vec![],
                        vec![XmlNode::text(
                            attributes.get(id).map(String::as_str).unwrap_or(id),
                        )],
                    );
                    *changed = true;
                }
            }
        }
        _ => {}
    }
    *changed |= before != children.len();
    Some(e.with_children(children))
}

/// Unknown namespaces, attributes and non-scalar content stay visible to the
/// strict comparison. Traversal and namespace scope do not impose a depth cap.
pub fn normalize(source: &[u8], kind: ImportDocument) -> Option<Vec<u8>> {
    normalize_with_shortcuts(source, kind, |_, _| None)
}

/// As `normalize`, allowing the consumer's form codec to project a leaf
/// shortcut to the spelling of the host that produced the readback.
pub fn normalize_with_shortcuts(
    source: &[u8],
    kind: ImportDocument,
    mut project: impl FnMut(&str, &str) -> Option<String>,
) -> Option<Vec<u8>> {
    normalize_with_handler_losses(source, kind, project, Some(&mut Vec::new()))
}

/// Pass None after slot projection: two distinct slots can have the same
/// event name and no callType in an ordinary form's readback.
pub fn normalize_with_handler_losses(
    source: &[u8],
    kind: ImportDocument,
    project: fn(&str, &str) -> Option<String>,
    mut dropped: Option<&mut Vec<DroppedHandler>>,
) -> Option<Vec<u8>> {
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    let expected = match kind {
        ImportDocument::Metadata => ("MetaDataObject", "http://v8.1c.ru/8.3/MDClasses"),
        ImportDocument::Form => ("Form", "http://v8.1c.ru/8.3/xcf/logform"),
        ImportDocument::CommandInterface => {
            ("CommandInterface", "http://v8.1c.ru/8.3/xcf/extrnprops")
        }
    };
    let mut ns = Namespaces::new();
    let undo = enter(root, &mut ns);
    let family = uri(root, &ns).to_owned();
    if root.name().local() != expected.0 || (!family.is_empty() && family != expected.1) {
        return None;
    }
    struct Frame<'a> {
        source: &'a XmlElement,
        next: usize,
        children: Vec<XmlNode>,
        family_member: bool,
        undo: Undo,
    }
    let mut stack = vec![Frame {
        source: root,
        family_member: true,
        next: 0,
        children: vec![],
        undo,
    }];
    let mut changed = false;
    let output = loop {
        let current = stack.last_mut()?;
        if let Some(node) = current.source.children().get(current.next) {
            current.next += 1;
            if let XmlNode::Element(child) = node {
                let undo = enter(child, &mut ns);
                stack.push(Frame {
                    source: child,
                    family_member: uri(child, &ns) == family,
                    next: 0,
                    children: vec![],
                    undo,
                });
            } else {
                current.children.push(node.clone());
            }
        } else {
            let completed = stack.pop()?;
            let metadata_command = matches!(kind, ImportDocument::Metadata)
                && matches!(stack.len(), 3 | 5)
                && stack.iter().all(|frame| frame.family_member)
                && match stack.as_slice() {
                    [_, owner, properties] => {
                        owner.source.name().local() == "CommonCommand"
                            && properties.source.name().local() == "Properties"
                    }
                    [_, _, children, command, properties] => {
                        children.source.name().local() == "ChildObjects"
                            && command.source.name().local() == "Command"
                            && properties.source.name().local() == "Properties"
                    }
                    _ => false,
                };
            let is_shortcut = (matches!(kind, ImportDocument::Form) || metadata_command)
                && !family.is_empty()
                && completed.source.name().local() == "Shortcut"
                && uri(completed.source, &ns) == family
                && no_attributes(completed.source);
            let output = transform(
                completed.source,
                completed.children,
                &ns,
                &family,
                kind,
                &mut changed,
                dropped.as_deref_mut(),
            );
            leave(completed.undo, &mut ns);
            if let Some(parent) = stack.last_mut() {
                if let Some(mut output) = output {
                    if is_shortcut
                        && uri(parent.source, &ns) == family
                        && let [XmlNode::Text(value)] = output.children()
                        && let Some(local) = project(parent.source.name().local(), value.value())
                        && local != value.value()
                    {
                        output = output.with_children(vec![XmlNode::text(local)]);
                        changed = true;
                    }
                    parent.children.push(XmlNode::Element(output));
                }
            } else {
                break output?;
            }
        }
    };
    if !changed {
        return None;
    }
    XmlWriter::to_vec_with_policy(
        &document.with_root(output),
        LexicalPolicy::Preserve,
        SourceOperationPolicy::Source,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_attributes_use_their_actual_parent_namespace_scope() {
        for (namespace, expected) in [
            ("urn:foreign", "17"),
            ("http://v8.1c.ru/8.3/xcf/logform", "Result"),
        ] {
            let input = format!(
                "<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:p=\"http://v8.1c.ru/8.3/xcf/logform\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\"><ReportResult xsi:type=\"xs:decimal\">17</ReportResult><Attributes xmlns:p=\"{namespace}\"><p:Attribute id=\"17\" name=\"Result\"/></Attributes></Form>"
            );
            let expected = input.replace(
                "<ReportResult xsi:type=\"xs:decimal\">17</ReportResult>",
                &format!("<ReportResult>{expected}</ReportResult>"),
            );
            assert_eq!(
                normalize(input.as_bytes(), ImportDocument::Form).unwrap(),
                expected.as_bytes()
            );
        }
    }
    #[test]
    fn nil_groups_use_native_uuid_spellings_and_keep_comments_and_order() {
        for nil in [
            " 00000000-0000-0000-0000-000000000000 ",
            "00000000000000000000000000000000",
            "{00000000-0000-0000-0000-000000000000}",
        ] {
            let input = format!(
                "<CommandInterface><GroupsOrder><!--<Group>{nil}</Group>--><Group>{nil}</Group><Group>11111111-2222-4333-8444-555555555555</Group><Group>NavigationPanelOrdinary</Group></GroupsOrder></CommandInterface>"
            );
            let expected = input.replacen(&format!("--><Group>{nil}</Group>"), "-->", 1);
            assert_eq!(
                normalize(input.as_bytes(), ImportDocument::CommandInterface).unwrap(),
                expected.as_bytes()
            );
        }
    }
    #[test]
    fn unknown_namespaces_and_non_scalar_events_remain_significant() {
        let input = "<f:Form xmlns:f=\"http://v8.1c.ru/8.3/xcf/logform\"><f:Button><f:BackColor>auto</f:BackColor><x:BackColor xmlns:x=\"urn:unknown\">auto</x:BackColor></f:Button></f:Form>";
        assert_eq!(
            normalize(input.as_bytes(), ImportDocument::Form).unwrap(),
            input
                .replace("<f:BackColor>auto</f:BackColor>", "")
                .as_bytes()
        );
        for input in [
            "<Form><Events><Event name=\"Run\"><Unknown/></Event><Event name=\"Run\">Last</Event></Events></Form>",
            "<Form xmlns:xsi=\"urn:unknown\"><ReportResult xsi:type=\"xs:decimal\">17</ReportResult></Form>",
        ] {
            assert_eq!(normalize(input.as_bytes(), ImportDocument::Form), None);
        }
    }
}
