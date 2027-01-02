//! Localized XML on import. Existing chart patches have a separate policy.
pub mod fresh;

use ibcmd_core::source_policy::SourceOperationPolicy;
use std::collections::BTreeMap;

use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const MD: &str = "http://v8.1c.ru/8.3/MDClasses";
const XR: &str = "http://v8.1c.ru/8.3/xcf/readable";
const V8: &str = "http://v8.1c.ru/8.1/data/core";

fn namespaces(
    element: &XmlElement,
    inherited: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut result = inherited.clone();
    for attribute in element.attributes() {
        if let AttributeKind::Namespace(prefix) = attribute.kind() {
            result.insert(
                prefix.clone().unwrap_or_default(),
                attribute.value().to_owned(),
            );
        }
    }
    result
}

fn named(element: &XmlElement, ns: &BTreeMap<String, String>, uri: &str, local: &str) -> bool {
    element.name().local() == local
        && ns
            .get(element.name().prefix().unwrap_or_default())
            .map(String::as_str)
            == Some(uri)
}

fn empty_language(item: &XmlElement, inherited: &BTreeMap<String, String>) -> bool {
    let ns = namespaces(item, inherited);
    if !named(item, &ns, V8, "item")
        || item
            .attributes()
            .iter()
            .any(|a| !matches!(a.kind(), AttributeKind::Namespace(_)))
    {
        return false;
    }
    let mut contents = 0;
    if !item.children().iter().all(|node| match node {
        XmlNode::Text(t) => t.value().trim().is_empty(),
        XmlNode::Element(e) => {
            let ns = namespaces(e, &ns);
            if named(e, &ns, V8, "content") {
                contents += 1;
            }
            (named(e, &ns, V8, "lang") || named(e, &ns, V8, "content"))
                && e.attributes()
                    .iter()
                    .all(|a| matches!(a.kind(), AttributeKind::Namespace(_)))
                && e.children()
                    .iter()
                    .all(|n| matches!(n, XmlNode::Text(_) | XmlNode::CData(_)))
        }
        _ => false,
    }) || contents > 1
    {
        return false;
    }
    let mut languages = item.children().iter().filter_map(|node| match node {
        XmlNode::Element(element) if named(element, &namespaces(element, &ns), V8, "lang") => {
            Some(element)
        }
        _ => None,
    });
    let Some(language) = languages.next() else {
        return false;
    };
    languages.next().is_none()
        && language
            .attributes()
            .iter()
            .all(|a| matches!(a.kind(), AttributeKind::Namespace(_)))
        && language.children().iter().all(|node| match node {
            XmlNode::Text(text) => text.value().trim().is_empty(),
            XmlNode::CData(text) => text.value().trim().is_empty(),
            _ => false,
        })
}

/// One flag per standard section synonym item, in descriptor order. The
/// descriptor compiler needs the original namespaces and attributes to prove
/// which unlocalized entries it may omit from the stored record.
pub fn unlocalized_standard_synonyms(source: &[u8], kind: &str) -> Option<Vec<bool>> {
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    let ns = namespaces(root, &BTreeMap::new());
    if !named(root, &ns, MD, "MetaDataObject") {
        return None;
    }
    let mut parents = vec![(root, ns)];
    for (uri, local) in [
        (MD, kind),
        (MD, "Properties"),
        (MD, "StandardTabularSections"),
        (XR, "StandardTabularSection"),
        (XR, "Synonym"),
    ] {
        let mut next = Vec::new();
        for (parent, ns) in parents {
            for child in parent.children() {
                if let XmlNode::Element(element) = child
                    && element.name().local() == local
                {
                    let scope = namespaces(element, &ns);
                    if !named(element, &scope, uri, local) {
                        return None;
                    }
                    next.push((element, scope));
                }
            }
        }
        parents = next;
    }
    let mut items = Vec::new();
    for (synonym, ns) in parents {
        for child in synonym.children() {
            if let XmlNode::Element(item) = child {
                items.push(empty_language(item, &ns));
            }
        }
    }
    Some(items)
}

fn rewrite(element: &XmlElement, changed: &mut bool) -> XmlElement {
    struct Frame<'a> {
        source: &'a XmlElement,
        undo: crate::import_forms::Undo,
        state: u8,
        next: usize,
        children: Vec<XmlNode>,
    }
    fn frame<'a>(
        element: &'a XmlElement,
        ns: &mut BTreeMap<String, String>,
        state: u8,
    ) -> Frame<'a> {
        let undo = crate::import_forms::enter(element, ns);
        let state = if named(element, ns, MD, "StandardTabularSections") {
            1
        } else if state == 1 && named(element, ns, XR, "StandardTabularSection") {
            2
        } else if state == 2 && named(element, ns, XR, "Synonym") {
            3
        } else {
            0
        };
        Frame {
            source: element,
            undo,
            state,
            next: 0,
            children: Vec::new(),
        }
    }
    let mut ns = BTreeMap::new();
    let mut stack = vec![frame(element, &mut ns, 0)];
    loop {
        let current = stack.last_mut().expect("root frame remains until return");
        if let Some(node) = current.source.children().get(current.next) {
            current.next += 1;
            match node {
                XmlNode::Element(child) if current.state == 3 && empty_language(child, &ns) => {
                    *changed = true
                }
                XmlNode::Element(child) => {
                    let next = frame(child, &mut ns, current.state);
                    stack.push(next);
                }
                other => current.children.push(other.clone()),
            }
        } else {
            let completed = stack.pop().expect("current frame exists");
            let output = if completed.state == 3
                && completed.source.children().len() != completed.children.len()
                && completed
                    .children
                    .iter()
                    .all(|n| matches!(n, XmlNode::Text(t) if t.value().trim().is_empty()))
            {
                XmlElement::with_parts(
                    completed.source.name().clone(),
                    completed.source.attributes().to_vec(),
                    vec![],
                )
            } else {
                completed.source.with_children(completed.children)
            };
            crate::import_forms::leave(completed.undo, &mut ns);
            if let Some(parent) = stack.last_mut() {
                parent.children.push(XmlNode::Element(output));
            } else {
                return output;
            }
        }
    }
}

/// Returns a rewritten document only when the measured rule applies. Invalid
/// or unmodeled XML is left to the caller's strict comparison, never accepted.
pub fn without_empty_standard_tabular_synonyms(source: &[u8]) -> Option<Vec<u8>> {
    let document = XmlReader::from_slice(source).ok()?;
    let mut changed = false;
    let root = rewrite(document.root(), &mut changed);
    if !changed {
        return None;
    }
    XmlWriter::to_vec_with_policy(
        &document.with_root(root),
        LexicalPolicy::Preserve,
        SourceOperationPolicy::Source,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_documents_have_no_fixed_size_or_depth_ceiling() {
        let inner = format!(
            "<StandardTabularSections xmlns=\"{MD}\" xmlns:r=\"{XR}\" xmlns:c=\"{V8}\"><r:StandardTabularSection><r:Synonym><c:item><c:lang/><c:content>Drop</c:content></c:item></r:Synonym></r:StandardTabularSection></StandardTabularSections>"
        );
        for padding in ["x".repeat(33_554_433), String::new()] {
            let depth = if padding.is_empty() { 1024 } else { 1 };
            let source = format!(
                "<root>{padding}{}{inner}{}</root>",
                "<nested>".repeat(depth),
                "</nested>".repeat(depth)
            );
            let output = without_empty_standard_tabular_synonyms(source.as_bytes())
                .expect("source normalization must not impose a graph-size ceiling");
            let output = std::str::from_utf8(&output).unwrap();
            assert!(!output.contains("Drop"));
            assert!(output.contains(&padding));
        }
    }

    #[test]
    fn namespace_aliases_and_mixed_items_keep_localized_values() {
        let source = format!(
            "<StandardTabularSections xmlns=\"{MD}\" xmlns:r=\"{XR}\" xmlns:c=\"{V8}\"><r:StandardTabularSection><r:Synonym><c:item><c:lang>ru</c:lang><c:content>Keep</c:content></c:item><c:item><c:lang></c:lang><c:content>Drop</c:content></c:item></r:Synonym></r:StandardTabularSection></StandardTabularSections>"
        );
        let result =
            String::from_utf8(without_empty_standard_tabular_synonyms(source.as_bytes()).unwrap())
                .unwrap();
        assert!(result.contains("Keep"));
        assert!(!result.contains("Drop"));
        assert_eq!(
            without_empty_standard_tabular_synonyms(result.as_bytes()),
            None
        );
        assert_eq!(
            without_empty_standard_tabular_synonyms(source.replace(XR, "urn:other").as_bytes()),
            None
        );
        assert_eq!(
            without_empty_standard_tabular_synonyms(
                source
                    .replace("<c:lang></c:lang>", "<c:lang extra=\"keep\"/>")
                    .as_bytes()
            ),
            None
        );
    }
}
