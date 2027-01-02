//! Fresh main configurations only. See docs/evidence/empty-lang.md.
use super::{MD, V8, XR, named, namespaces};
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};
use ibcmd_core::source_policy::SourceOperationPolicy;
use std::collections::BTreeMap;

const FORM: &str = "http://v8.1c.ru/8.3/xcf/logform";
type Scope = BTreeMap<String, String>;

#[derive(Clone, Copy)]
enum Position<'a> {
    Metadata,
    Object(&'a str),
    Children(&'a str),
    Properties(&'a str),
    Sections,
    Section,
    Attributes,
    Attribute,
    Form,
    Localized,
}

// The transitions are acyclic. Only a catalog section can nest another
// ChildObjects list, and it can contain attributes only.
fn descend<'a>(parent: Position<'a>, uri: &str, tag: &'a str) -> Option<Position<'a>> {
    use Position::*;
    Some(match (parent, uri, tag) {
        (
            Metadata,
            MD,
            "Configuration" | "Catalog" | "ChartOfAccounts" | "CommonCommand" | "CommonForm"
            | "Enum",
        ) => Object(tag),
        (Object(kind), MD, "Properties") => Properties(kind),
        (Object(kind @ ("Catalog" | "TabularSection" | "Enum")), MD, "ChildObjects") => {
            Children(kind)
        }
        (Children("Catalog"), MD, "Attribute" | "TabularSection" | "Command")
        | (Children("TabularSection"), MD, "Attribute")
        | (Children("Enum"), MD, "EnumValue") => Object(tag),
        (Properties(_), MD, "Synonym")
        | (
            Properties("Attribute" | "TabularSection" | "Command" | "CommonCommand"),
            MD,
            "ToolTip",
        )
        | (
            Properties("Catalog" | "ChartOfAccounts"),
            MD,
            "ObjectPresentation" | "ExtendedObjectPresentation",
        )
        | (
            Properties("Catalog" | "ChartOfAccounts" | "Enum"),
            MD,
            "ListPresentation" | "ExtendedListPresentation",
        )
        | (Properties("Catalog" | "ChartOfAccounts" | "Enum" | "CommonForm"), MD, "Explanation")
        | (Properties("CommonForm"), MD, "ExtendedPresentation")
        | (Section | Attribute, XR, "Synonym" | "ToolTip")
        | (Form, FORM, "Title") => Localized,
        (Properties("ChartOfAccounts"), MD, "StandardTabularSections") => Sections,
        (Sections, XR, "StandardTabularSection") => Section,
        (Properties("ChartOfAccounts"), MD, "StandardAttributes")
        | (Section, XR, "StandardAttributes") => Attributes,
        (Attributes, XR, "StandardAttribute") => Attribute,
        _ => return None,
    })
}

fn plain(element: &XmlElement) -> bool {
    element
        .attributes()
        .iter()
        .all(|a| matches!(a.kind(), AttributeKind::Namespace(_)))
}

fn xml_space(text: &str) -> bool {
    text.bytes()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

enum Change {
    Drop,
    BlankLanguage(XmlElement),
}

fn item_change(item: &XmlElement, ns: &Scope) -> Option<Change> {
    if !named(item, ns, V8, "item") || !plain(item) {
        return None;
    }
    let mut parts = item
        .children()
        .iter()
        .filter(|node| !matches!(node, XmlNode::Text(t) if xml_space(t.value())));
    let (Some(XmlNode::Element(lang)), Some(XmlNode::Element(content)), None) =
        (parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let scalar = |e: &XmlElement, name: &str| {
        plain(e)
            && named(e, &namespaces(e, ns), V8, name)
            && e.children().iter().all(|n| matches!(n, XmlNode::Text(_)))
    };
    if !scalar(lang, "lang") || !scalar(content, "content") {
        return None;
    }
    if content.children().is_empty() {
        return Some(Change::Drop);
    }
    if !lang.children().is_empty()
        && lang
            .children()
            .iter()
            .all(|n| matches!(n, XmlNode::Text(t) if xml_space(t.value())))
    {
        let mut children = item.children().to_vec();
        for child in &mut children {
            if let XmlNode::Element(e) = child
                && e.name().local() == "lang"
            {
                *e = e.with_children(Vec::new());
            }
        }
        return Some(Change::BlankLanguage(item.with_children(children)));
    }
    None
}

fn rewrite(element: &XmlElement, ns: &Scope, pos: Position<'_>, dropped: &mut usize) -> XmlElement {
    let mut children = Vec::new();
    for node in element.children() {
        if let XmlNode::Element(child) = node {
            let scope = namespaces(child, ns);
            if matches!(pos, Position::Localized)
                && plain(element)
                && let Some(change) = item_change(child, &scope)
            {
                match change {
                    Change::Drop => *dropped += 1,
                    Change::BlankLanguage(item) => children.push(XmlNode::Element(item)),
                }
                continue;
            }
            if let Some(uri) = scope.get(child.name().prefix().unwrap_or_default())
                && let Some(next) = descend(pos, uri, child.name().local())
            {
                let before = *dropped;
                let rewritten = rewrite(child, &scope, next, dropped);
                // The form writer omits a root title with no translations.
                if matches!(pos, Position::Form)
                    && *dropped != before
                    && rewritten.children().is_empty()
                {
                    continue;
                }
                children.push(XmlNode::Element(rewritten));
                continue;
            }
        }
        children.push(node.clone());
    }
    if matches!(pos, Position::Localized)
        && children.len() != element.children().len()
        && children
            .iter()
            .all(|n| matches!(n, XmlNode::Text(t) if xml_space(t.value())))
    {
        // Discard indentation and the paired raw tags. The export writes
        // a self-closing property, which the stage guard indexes as empty.
        return XmlElement::with_parts(
            element.name().clone(),
            element.attributes().to_vec(),
            Vec::new(),
        );
    }
    element.with_children(children)
}

// Most descriptors need no changes. Avoid building and cloning their trees.
fn has_candidate(source: &[u8]) -> bool {
    use quick_xml::{Reader, events::Event};

    let mut reader = Reader::from_reader(source);
    let mut content = false;
    let mut language = false;
    while let Ok(event) = reader.read_event() {
        match &event {
            Event::Eof => break,
            Event::Empty(tag) if tag.local_name().as_ref() == b"content" => return true,
            Event::End(_) if content => return true,
            Event::Text(text) if language && text.iter().all(u8::is_ascii_whitespace) => {
                return true;
            }
            _ => {}
        }
        content = matches!(&event, Event::Start(tag) if tag.local_name().as_ref() == b"content");
        language = matches!(&event, Event::Start(tag) if tag.local_name().as_ref() == b"lang");
    }
    false
}

/// Return rewritten XML and the number of omitted entries. A nonempty
/// translation survives even if its language is empty, unknown or repeated.
pub fn normalize(source: &[u8]) -> Option<(Vec<u8>, usize)> {
    if !has_candidate(source) {
        return None;
    }
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    let ns = namespaces(root, &Scope::new());
    let pos = if named(root, &ns, MD, "MetaDataObject") {
        Position::Metadata
    } else if named(root, &ns, FORM, "Form") {
        Position::Form
    } else {
        return None;
    };
    let mut dropped = 0;
    let root = rewrite(root, &ns, pos, &mut dropped);
    if dropped == 0 && root == *document.root() {
        return None;
    }
    let xml = XmlWriter::to_vec_with_policy(
        &document.with_root(root),
        LexicalPolicy::Preserve,
        SourceOperationPolicy::Source,
    )
    .ok()?;
    Some((xml, dropped))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: &str = "<c:item><c:lang>ru</c:lang><c:content/></c:item>";

    fn source(kind: &str, body: &str) -> String {
        format!(
            r#"<MetaDataObject xmlns="{MD}" xmlns:r="{XR}" xmlns:c="{V8}"><{kind}>{body}</{kind}></MetaDataObject>"#
        )
    }

    #[test]
    fn only_empty_content_disappears_from_a_fresh_section_synonym() {
        let keep = "<c:item><c:lang/><c:content>A</c:content></c:item>\
                    <c:item><c:lang>zz</c:lang><c:content>B</c:content></c:item>\
                    <c:item><c:lang>ru</c:lang><c:content>C</c:content></c:item>\
                    <c:item><c:lang>ru</c:lang><c:content>D</c:content></c:item>";
        let xml = source(
            "ChartOfAccounts",
            &format!(
                "<Properties><StandardTabularSections><r:StandardTabularSection>\
                 <r:Synonym>{EMPTY}{keep}{EMPTY}</r:Synonym><r:ToolTip>{EMPTY}</r:ToolTip>\
                 <r:StandardAttributes><r:StandardAttribute><r:Synonym>{EMPTY}</r:Synonym>\
                 </r:StandardAttribute></r:StandardAttributes></r:StandardTabularSection>\
                 </StandardTabularSections></Properties>"
            ),
        );
        let (result, count) = normalize(xml.as_bytes()).unwrap();
        assert_eq!(count, 4);
        let expected = xml
            .replace(EMPTY, "")
            .replace("<r:ToolTip></r:ToolTip>", "<r:ToolTip/>")
            .replace("<r:Synonym></r:Synonym>", "<r:Synonym/>");
        assert_eq!(result, expected.as_bytes());
        assert!(normalize(&result).is_none());
    }

    #[test]
    fn blank_language_is_empty_but_space_content_is_data() {
        let xml = source(
            "Configuration",
            "<Properties><Synonym><c:item><c:lang> \t</c:lang><c:content> </c:content></c:item></Synonym></Properties>",
        );
        let (result, dropped) = normalize(xml.as_bytes()).unwrap();
        assert_eq!(dropped, 0);
        assert_eq!(result, xml.replace("> \t<", "><").as_bytes());
        assert!(normalize(&result).is_none());
    }

    #[test]
    fn measured_owners_only() {
        for (owner, property) in [
            ("Configuration", "Synonym"),
            ("Catalog", "ExtendedObjectPresentation"),
            ("CommonForm", "ExtendedPresentation"),
            ("CommonCommand", "ToolTip"),
            ("Enum", "Explanation"),
        ] {
            let xml = source(
                owner,
                &format!("<Properties><{property}>{EMPTY}</{property}></Properties>"),
            );
            assert_eq!(normalize(xml.as_bytes()).unwrap().1, 1);
        }
        let xml = source(
            "Catalog",
            &format!(
                "<ChildObjects><TabularSection><ChildObjects><Attribute><Properties>\
                 <ToolTip>{EMPTY}</ToolTip></Properties></Attribute></ChildObjects>\
                 </TabularSection></ChildObjects>"
            ),
        );
        assert_eq!(normalize(xml.as_bytes()).unwrap().1, 1);
        for other in [
            xml.replace("Catalog", "Document"),
            xml.replace(V8, "urn:foreign"),
            xml.replace("<c:content/>", "<c:content extra='keep'/>"),
            xml.replace("<c:content/>", "<c:content><c:other/></c:content>"),
            xml.replace("<c:lang>ru</c:lang>", ""),
            xml.replace("<c:item>", "<c:item extra='keep'>"),
        ] {
            assert!(normalize(other.as_bytes()).is_none());
        }
    }

    #[test]
    fn form_title_only_at_the_root() {
        let xml = format!(
            r#"<Form xmlns="{FORM}" xmlns:c="{V8}"><Title>{EMPTY}</Title><ChildItems><Title>{EMPTY}</Title></ChildItems></Form>"#
        );
        let (result, count) = normalize(xml.as_bytes()).unwrap();
        assert_eq!(count, 1);
        let expected = xml.replacen(&format!("<Title>{EMPTY}</Title>"), "", 1);
        assert_eq!(result, expected.as_bytes());
    }
}
