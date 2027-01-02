//! Locate a failed comparison without copying source values into diagnostics.
//! This does not decide whether a source is admissible.
use super::{attributes, indentation, nodes, preserve_space, used_prefixes};
use crate::{XmlElement, XmlNode, XmlReader};
use quick_xml::{Reader, events::Event};
use std::collections::HashMap;

#[derive(Default)]
struct Positions {
    before: Vec<usize>,
    elements: Vec<usize>,
    after: Vec<usize>,
}

fn positions(bytes: &[u8]) -> Option<Positions> {
    let content = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut reader = Reader::from_reader(content);
    let mut offsets = Positions::default();
    let mut depth = 0usize;
    loop {
        let offset = bytes.len() - content.len() + reader.buffer_position() as usize;
        match reader.read_event().ok()? {
            Event::Start(_) => {
                offsets.elements.push(offset);
                depth += 1;
            }
            Event::Empty(_) => offsets.elements.push(offset),
            Event::End(_) => depth = depth.checked_sub(1)?,
            Event::Comment(_) | Event::PI(_) | Event::DocType(_) if depth == 0 => {
                if offsets.elements.is_empty() {
                    offsets.before.push(offset)
                } else {
                    offsets.after.push(offset)
                }
            }
            Event::Eof => return Some(offsets),
            _ => {}
        }
    }
}

fn exterior(a: &[XmlNode], b: &[XmlNode], positions: &[usize], end: usize) -> Option<String> {
    let (a, b) = (super::outside(a), super::outside(b));
    let index = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    (a.len() != index || b.len() != index).then(|| {
        format!(
            "exterior node=/ source_byte={}",
            positions.get(index).unwrap_or(&end)
        )
    })
}

enum Visit<'a> {
    Element(&'a XmlElement, &'a XmlElement, bool, usize, usize),
    Content(Option<&'a XmlNode>, Option<&'a XmlNode>, usize, usize),
}

/// First differing XML node and its opening tag's zero-based offset in the
/// source, including the BOM. Never returns text, attribute values or snippets.
pub fn readback_difference(source: &[u8], exported: &[u8]) -> Option<String> {
    let a = XmlReader::from_slice(source).ok()?;
    let b = XmlReader::from_slice(exported).ok()?;
    let offsets = positions(source)?;
    if let Some(detail) = exterior(
        a.before_root(),
        b.before_root(),
        &offsets.before,
        *offsets.elements.first()?,
    ) {
        return Some(detail);
    }
    let used = used_prefixes(a.root(), b.root());
    let mut offsets_iter = offsets.elements.into_iter();
    let mut pending = vec![Visit::Element(a.root(), b.root(), false, 0, 0)];
    let mut path = String::new();
    while let Some(task) = pending.pop() {
        let (x, y, inherited, len, n) = match task {
            Visit::Element(x, y, inherited, len, n) => (x, y, inherited, len, n),
            Visit::Content(left, right, len, offset) => {
                path.truncate(len);
                let kind = match (left, right) {
                    (Some(XmlNode::Element(e)), None) => {
                        return Some(format!(
                            "missing-node node={path}/{} source_byte={}",
                            e.name().raw(),
                            offsets_iter.next()?
                        ));
                    }
                    (None, Some(XmlNode::Element(e))) => {
                        return Some(format!(
                            "extra-node node={path} child={} source_byte={offset}",
                            e.name().raw()
                        ));
                    }
                    (Some(_), None) => "missing-content",
                    (None, Some(_)) => "extra-content",
                    (Some(XmlNode::Text(_)), Some(XmlNode::Text(_))) => "text",
                    _ => "content",
                };
                return Some(format!("{kind} node={path} source_byte={offset}"));
            }
        };
        path.truncate(len);
        path.push('/');
        path.push_str(x.name().raw());
        if n != 0 {
            path.push_str(&format!("[{n}]"))
        }
        let offset = offsets_iter.next()?;
        if x.name() != y.name() {
            return Some(format!("element node={path} source_byte={offset}"));
        }
        let left = attributes(x, &used);
        let right = attributes(y, &used);
        if left != right {
            let i = left.iter().zip(&right).take_while(|(a, b)| a == b).count();
            let key = left
                .get(i)
                .into_iter()
                .chain(right.get(i))
                .min()?
                .0
                .as_str();
            let name = match key.split_once(':')? {
                ("n", "") => "xmlns".to_owned(),
                ("n", name) => format!("xmlns:{name}"),
                (_, name) => name.to_owned(),
            };
            return Some(format!(
                "attribute node={path}/@{name} source_byte={offset}"
            ));
        }
        let preserve = preserve_space(x, inherited);
        let structural = !preserve && indentation(x.children()) && indentation(y.children());
        let left = nodes(x.children(), structural);
        let right = nodes(y.children(), structural);
        let base = pending.len();
        let mut indices = HashMap::new();
        for i in 0..left.len().max(right.len()) {
            match (left.get(i).copied(), right.get(i).copied()) {
                (Some(XmlNode::Element(l)), Some(XmlNode::Element(r))) => {
                    let n = indices.entry(l.name().raw()).or_insert(0);
                    *n += 1;
                    pending.push(Visit::Element(l, r, preserve, path.len(), *n))
                }
                (Some(XmlNode::Text(l)), Some(XmlNode::Text(r))) if l.value() == r.value() => {}
                (l, r) if l == r => {}
                (l, r) => {
                    pending.push(Visit::Content(l, r, path.len(), offset));
                    break;
                }
            }
        }
        pending[base..].reverse();
    }
    exterior(a.after_root(), b.after_root(), &offsets.after, source.len())
}

// Name sibling controls independently of their position. Otherwise a single
// insertion looks like a change to every property of the following controls.
fn form_children(element: &XmlElement) -> Vec<(String, &XmlElement)> {
    let mut counts = HashMap::new();
    let mut children = Vec::new();
    for node in element.children() {
        let XmlNode::Element(child) = node else {
            continue;
        };
        let mut key = child.name().raw().to_owned();
        for attr in ["name", "id"] {
            if let Some(value) = child
                .attributes()
                .iter()
                .find(|a| matches!(a.kind(), crate::AttributeKind::Ordinary(n) if n.raw() == attr))
            {
                key.push_str(&format!("[{attr}={:?}]", value.value()));
                break;
            }
        }
        let count = counts.entry(key.clone()).or_insert(0usize);
        *count += 1;
        if *count > 1 {
            key.push_str(&format!("[{count}]"));
        }
        children.push((key, child));
    }
    children
}

fn form_content(
    element: &XmlElement,
    structural: bool,
) -> Vec<(usize, std::mem::Discriminant<XmlNode>, &str)> {
    nodes(element.children(), structural)
        .into_iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let value = match node {
                XmlNode::Element(_) => return None,
                XmlNode::Text(text) => text.value(),
                XmlNode::CData(text) => text.value(),
                XmlNode::Comment(text) => text.value(),
                XmlNode::ProcessingInstruction(text) | XmlNode::DocType(text) => text.value(),
            };
            Some((index, std::mem::discriminant(node), value))
        })
        .collect()
}

fn missing_subtree(changes: &mut Vec<String>, path: String, element: &XmlElement) {
    let mut pending = vec![(path, element)];
    while let Some((path, element)) = pending.pop() {
        for (key, child) in form_children(element) {
            pending.push((format!("{path}/{key}"), child));
        }
        changes.push(path);
    }
}

/// All changes in a form, using the same formatting rules as source
/// comparison. Include control identities but never echo property values.
pub fn form_readback_differences(
    source: &[u8],
    exported: &[u8],
) -> Result<Vec<String>, crate::XmlError> {
    use std::collections::{BTreeMap, BTreeSet};
    let a = XmlReader::from_slice(source)?;
    let b = XmlReader::from_slice(exported)?;
    let used = used_prefixes(a.root(), b.root());
    let mut differences = Vec::new();
    if super::outside(a.before_root()) != super::outside(b.before_root())
        || super::outside(a.after_root()) != super::outside(b.after_root())
    {
        differences.push("document outside Form".to_owned());
    }
    let mut pending = vec![(a.root(), b.root(), String::from("Form"), false)];
    while let Some((left, right, path, inherited)) = pending.pop() {
        if left.name() != right.name() {
            differences.push(format!("{path} element name"));
        }
        let requested: BTreeMap<_, _> = attributes(left, &used).into_iter().collect();
        let actual: BTreeMap<_, _> = attributes(right, &used).into_iter().collect();
        for key in requested
            .keys()
            .chain(actual.keys())
            .collect::<BTreeSet<_>>()
        {
            if requested.get(key) != actual.get(key) {
                let name = match key.split_once(':') {
                    Some(("n", "")) => "xmlns".to_owned(),
                    Some(("n", prefix)) => format!("xmlns:{prefix}"),
                    Some((_, name)) => name.to_owned(),
                    None => key.clone(),
                };
                differences.push(format!("{path}/@{name}"));
            }
        }
        let preserve = preserve_space(left, inherited);
        let structural = !preserve && indentation(left.children()) && indentation(right.children());
        if form_content(left, structural) != form_content(right, structural) {
            differences.push(path.clone());
        }
        let expected = form_children(left);
        let found = form_children(right);
        let mut by_key: HashMap<_, _> = found
            .iter()
            .enumerate()
            .map(|(i, (key, child))| (key, (i, *child)))
            .collect();
        let mut last = None;
        for (key, child) in &expected {
            let Some((position, other)) = by_key.remove(key) else {
                missing_subtree(&mut differences, format!("missing {path}/{key}"), child);
                continue;
            };
            if last.is_some_and(|previous| position < previous) {
                differences.push(format!("order {path}/{key}"));
            }
            last = Some(position);
            pending.push((*child, other, format!("{path}/{key}"), preserve));
        }
        for (key, child) in &found {
            if by_key.contains_key(key) {
                missing_subtree(&mut differences, format!("unexpected {path}/{key}"), child);
            }
        }
    }
    differences.sort();
    Ok(differences)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_differences_follow_named_siblings_and_keep_all_properties() {
        let expected =
            br#"<Form><ChildItems><InputField name="New"/><InputField name="Kept" id="2">
            <DataPath>First</DataPath><TextColor>auto</TextColor><Font bold="true"/>
            <Title>A</Title><Title>B</Title></InputField></ChildItems></Form>"#;
        let actual =
            br#"<Form><ChildItems><InputField name="Kept" id="7"><DataPath>Second</DataPath>
            <BackColor>auto</BackColor><Font bold="false"/><Title>A</Title><Title>C</Title>
            </InputField></ChildItems></Form>"#;
        let changes = form_readback_differences(expected, actual).unwrap();
        assert_eq!(changes.len(), 7, "{changes:?}");
        for property in [
            "@id",
            "DataPath",
            "TextColor",
            "BackColor",
            "Font/@bold",
            "Title[2]",
        ] {
            assert!(
                changes
                    .iter()
                    .any(|c| c.contains("Kept") && c.ends_with(property)),
                "{changes:?}"
            );
        }
        assert!(changes.iter().any(|c| c.contains("New")));
        assert!(
            form_readback_differences(expected, expected)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn readback_depth_and_namespace_diagnostics() {
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(|| {
                let doc = format!("{}leaf{}", "<n>".repeat(4096), "</n>".repeat(4096));
                let detail =
                    readback_difference(doc.as_bytes(), doc.replace("leaf", "other").as_bytes())
                        .unwrap();
                assert!(detail.starts_with("text node=/n/n[1]"));
            })
            .unwrap()
            .join()
            .unwrap();
        for (a, b, expected) in [
            (
                "<r xmlns='a'/>",
                "<r xmlns='b'/>",
                "attribute node=/r/@xmlns source_byte=0",
            ),
            (
                "<r xmlns:p='a'><p:t/></r>",
                "<r xmlns:p='b'><p:t/></r>",
                "attribute node=/r/@xmlns:p source_byte=0",
            ),
            (
                "<?a x?><r>a</r>",
                "<?a y?><r>b</r>",
                "exterior node=/ source_byte=0",
            ),
            (
                "<r/><!--x-->",
                "<r/><!--y-->",
                "exterior node=/ source_byte=4",
            ),
        ] {
            assert_eq!(
                readback_difference(a.as_bytes(), b.as_bytes()).as_deref(),
                Some(expected)
            );
        }
    }

    #[test]
    fn readback_locates_nested_values_without_echoing_them() {
        assert_eq!(
            readback_difference(
                b"<r><a>&amp;</a><b>x</b></r>",
                b"<r><a>&#38;</a><b>y</b></r>"
            )
            .as_deref(),
            Some("text node=/r/b[1] source_byte=15")
        );
        let source = "\u{feff}<r>\n <a>я</a><a k='secret'>private</a></r>";
        let offset = source.find("<a k").unwrap();
        for (edit, kind, path) in [
            (source.replace("private", "redacted"), "text", "/r/a[2]"),
            (
                source.replace("secret", "redacted"),
                "attribute",
                "/r/a[2]/@k",
            ),
            (
                source.replace("<a k='secret'>private</a>", ""),
                "missing-node",
                "/r/a",
            ),
        ] {
            assert_eq!(
                readback_difference(source.as_bytes(), edit.as_bytes()),
                Some(format!("{kind} node={path} source_byte={offset}"))
            );
        }
        assert_eq!(readback_difference(b"<bad", b"<r/>"), None);
    }
}
