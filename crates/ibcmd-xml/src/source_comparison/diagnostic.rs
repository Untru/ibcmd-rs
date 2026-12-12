//! Locate a failed comparison without copying source values into diagnostics.
//! This does not decide whether a source is admissible.
use super::{attributes, indentation, nodes, preserve_space, used_prefixes};
use crate::{XmlElement, XmlNode, XmlReader};
use quick_xml::{Reader, events::Event};
use std::collections::BTreeSet;

fn starts(bytes: &[u8]) -> Option<Vec<usize>> {
    let content = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut reader = Reader::from_reader(content);
    let mut offsets = Vec::new();
    loop {
        let offset = bytes.len() - content.len() + reader.buffer_position() as usize;
        match reader.read_event().ok()? {
            Event::Start(_) | Event::Empty(_) => offsets.push(offset),
            Event::Eof => return Some(offsets),
            _ => {}
        }
    }
}

struct Cursor<'a> {
    offsets: std::vec::IntoIter<usize>,
    used: &'a BTreeSet<String>,
}

impl Cursor<'_> {
    // consume one start tag per element in document order
    fn visit(
        &mut self,
        a: &XmlElement,
        b: &XmlElement,
        inherited: bool,
        path: &mut String,
    ) -> Option<String> {
        let offset = self.offsets.next()?;
        let report = |kind: &str, path: &str| format!("{kind} node={path} source_byte={offset}");
        if a.name() != b.name() {
            return Some(report("element", path));
        }
        let left = attributes(a, self.used);
        let right = attributes(b, self.used);
        if left != right {
            let key = left
                .iter()
                .chain(&right)
                .find(|item| !left.contains(item) || !right.contains(item))?;
            let name = key.0.split_once(':')?.1;
            return Some(report("attribute", &format!("{path}/@{name}")));
        }
        let preserve = preserve_space(a, inherited);
        let structural = !preserve && indentation(a.children()) && indentation(b.children());
        let left = nodes(a.children(), structural);
        let right = nodes(b.children(), structural);
        let mut indices = std::collections::HashMap::new();
        for (i, node) in left.iter().enumerate() {
            let Some(other) = right.get(i) else {
                return Some(match node {
                    XmlNode::Element(e) => format!(
                        "missing-node node={path}/{} source_byte={}",
                        e.name().raw(),
                        self.offsets.next()?
                    ),
                    _ => report("missing-content", path),
                });
            };
            match (node, other) {
                (XmlNode::Element(x), XmlNode::Element(y)) => {
                    let name = x.name().raw();
                    let n = indices.entry(name).or_insert(0);
                    *n += 1;
                    let len = path.len();
                    path.push_str(&format!("/{name}[{n}]"));
                    if let Some(detail) = self.visit(x, y, preserve, path) {
                        return Some(detail);
                    }
                    path.truncate(len);
                }
                (XmlNode::Text(x), XmlNode::Text(y)) if x.value() == y.value() => {}
                (XmlNode::CData(x), XmlNode::CData(y)) if x.value() == y.value() => {}
                (XmlNode::Comment(x), XmlNode::Comment(y)) if x.value() == y.value() => {}
                (XmlNode::ProcessingInstruction(x), XmlNode::ProcessingInstruction(y))
                    if x.value() == y.value() => {}
                (XmlNode::Text(_), XmlNode::Text(_)) => return Some(report("text", path)),
                _ => return Some(report("content", path)),
            }
        }
        if let Some(extra) = right.get(left.len()) {
            let detail = match extra {
                XmlNode::Element(e) => format!(
                    "extra-node node={path} child={} source_byte={offset}",
                    e.name().raw()
                ),
                _ => report("extra-content", path),
            };
            return Some(detail);
        }
        None
    }
}

/// First differing XML node and its opening tag's zero-based offset in the
/// source, including the BOM. Never returns text, attribute values or snippets.
pub fn readback_difference(source: &[u8], exported: &[u8]) -> Option<String> {
    let a = XmlReader::from_slice(source).ok()?;
    let b = XmlReader::from_slice(exported).ok()?;
    let used = used_prefixes(a.root(), b.root());
    let mut cursor = Cursor {
        offsets: starts(source)?.into_iter(),
        used: &used,
    };
    cursor.visit(
        a.root(),
        b.root(),
        false,
        &mut format!("/{}", a.root().name().raw()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readback_locates_nested_values_without_echoing_them() {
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
