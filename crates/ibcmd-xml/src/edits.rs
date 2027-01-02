//! Positional text-edit pass over line-oriented 1C XML documents.
//!
//! `XmlEdits` locates every element by byte offset without re-serializing
//! untouched lines, so callers can remove, replace, or insert ordered child
//! elements in a single pass while preserving original formatting.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;

/// Error returned while scanning or applying positional edits to an XML document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlEditError(String);

impl XmlEditError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for XmlEditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for XmlEditError {}

/// Check the byte span of a token borrowed by a slice-based XML reader.
pub fn borrowed_span(xml: &[u8], token: &[u8]) -> Result<std::ops::Range<usize>, XmlEditError> {
    let invalid = || XmlEditError::new("invalid borrowed XML span");
    let start = token
        .as_ptr()
        .addr()
        .checked_sub(xml.as_ptr().addr())
        .ok_or_else(invalid)?;
    let end = start.checked_add(token.len()).ok_or_else(invalid)?;
    if xml.get(start..end) != Some(token) {
        return Err(invalid());
    }
    Ok(start..end)
}

/// One element of a written XML document, located by byte offsets.
#[derive(Debug, Clone)]
pub struct XmlEditElement {
    pub tag: String,
    pub id: Option<String>,
    line_start: usize,
    pub open_start: usize,
    close_line_start: usize,
    pub line_end: usize,
    pub self_closing: bool,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

fn line_start_of(xml: &str, offset: usize) -> usize {
    // Only indentation belongs to the edit. Inline siblings and ancestors
    // may share this line, including when the parent closes on it.
    let prefix = xml[..offset].trim_end_matches([' ', '\t']);
    if prefix.is_empty() || prefix.ends_with('\n') {
        prefix.len()
    } else {
        offset
    }
}

fn after_line_end(xml: &str, offset: usize) -> usize {
    let rest = &xml[offset..];
    if rest.starts_with("\r\n") {
        offset + 2
    } else if rest.starts_with('\n') {
        offset + 1
    } else {
        offset
    }
}

fn scan_elements(xml: &str) -> Result<Vec<XmlEditElement>, XmlEditError> {
    let bytes = xml.as_bytes();
    let mut elements: Vec<XmlEditElement> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut index = 0;
    while let Some(relative) = xml[index..].find('<') {
        let open = index + relative;
        match bytes.get(open + 1) {
            Some(b'?') => {
                index = xml[open..]
                    .find("?>")
                    .map(|end| open + end + 2)
                    .ok_or_else(|| XmlEditError::new("unterminated XML declaration"))?;
            }
            Some(b'!') => {
                index = xml[open..]
                    .find("-->")
                    .map(|end| open + end + 3)
                    .ok_or_else(|| XmlEditError::new("unterminated XML comment"))?;
            }
            Some(b'/') => {
                let close = xml[open..]
                    .find('>')
                    .map(|end| open + end)
                    .ok_or_else(|| XmlEditError::new("unterminated closing tag"))?;
                let element = stack
                    .pop()
                    .ok_or_else(|| XmlEditError::new("closing tag without an open element"))?;
                let tag = xml[open + 2..close].trim();
                if tag != elements[element].tag {
                    return Err(XmlEditError::new(format!(
                        "closing tag {tag} does not match {}",
                        elements[element].tag
                    )));
                }
                elements[element].close_line_start = line_start_of(xml, open);
                elements[element].line_end = after_line_end(xml, close + 1);
                index = close + 1;
            }
            _ => {
                let mut cursor = open + 1;
                let mut quote: Option<u8> = None;
                let close = loop {
                    let Some(&byte) = bytes.get(cursor) else {
                        return Err(XmlEditError::new("unterminated opening tag"));
                    };
                    match quote {
                        Some(q) if byte == q => quote = None,
                        Some(_) => {}
                        None if byte == b'"' || byte == b'\'' => quote = Some(byte),
                        None if byte == b'>' => break cursor,
                        None => {}
                    }
                    cursor += 1;
                };
                let inner = &xml[open + 1..close];
                let self_closing = inner.ends_with('/');
                let tag: String = inner
                    .chars()
                    .take_while(|ch| !ch.is_whitespace() && *ch != '/' && *ch != '>')
                    .collect();
                let id = inner.find(" id=\"").and_then(|at| {
                    let value = &inner[at + 5..];
                    value.find('"').map(|end| value[..end].to_owned())
                });
                let parent = stack.last().copied();
                let line_start = line_start_of(xml, open);
                let element = elements.len();
                elements.push(XmlEditElement {
                    tag,
                    id,
                    line_start,
                    open_start: open,
                    close_line_start: line_start,
                    line_end: after_line_end(xml, close + 1),
                    self_closing,
                    parent,
                    children: Vec::new(),
                });
                if let Some(parent) = parent {
                    elements[parent].children.push(element);
                }
                if !self_closing {
                    stack.push(element);
                }
                index = close + 1;
            }
        }
    }
    if !stack.is_empty() {
        return Err(XmlEditError::new(format!(
            "written form XML leaves {} element(s) open",
            stack.len()
        )));
    }
    Ok(elements)
}

/// Pending text edits against one written XML document, applied in one pass.
pub struct XmlEdits<'a> {
    pub xml: &'a str,
    pub elements: Vec<XmlEditElement>,
    removed: BTreeSet<usize>,
    /// `(start, end, replacement, child-order rank, sequence)`.
    edits: Vec<(usize, usize, String, usize, usize)>,
    /// Elements to add: `(parent, tag, body)`, placed once every removal is
    /// known so no element is anchored on a sibling a later rule removes.
    inserts: Vec<(usize, String, String)>,
    /// Lenient mode: an element not placed by the child-order lookup goes last
    /// among its siblings instead of failing closed.
    lenient: bool,
}

impl<'a> XmlEdits<'a> {
    pub fn new(xml: &'a str) -> Result<Self, XmlEditError> {
        Ok(Self {
            xml,
            elements: scan_elements(xml)?,
            removed: BTreeSet::new(),
            edits: Vec::new(),
            inserts: Vec::new(),
            lenient: false,
        })
    }

    pub fn new_lenient(xml: &'a str) -> Result<Self, XmlEditError> {
        let mut edits = Self::new(xml)?;
        edits.lenient = true;
        Ok(edits)
    }

    /// Queue a name change without replacing the content or changing the
    /// lookup key used for ordering edits to children.
    pub fn rename_in_output(&mut self, element: usize, name: &str) -> Result<(), XmlEditError> {
        let node = &self.elements[element];
        let mut positions = vec![node.open_start + 1];
        if !node.self_closing {
            let close = self.xml[node.close_line_start..node.line_end]
                .find("</")
                .ok_or_else(|| XmlEditError::new("missing closing tag"))?;
            positions.push(node.close_line_start + close + 2);
        }
        for start in positions {
            let end = start + node.tag.len();
            if self.xml.get(start..end) != Some(node.tag.as_str()) {
                return Err(XmlEditError::new("unexpected element name"));
            }
            self.edits
                .push((start, end, name.to_owned(), usize::MAX, self.edits.len()));
        }
        Ok(())
    }

    /// Replaces an element with `body` (CRLF-terminated lines) at its own
    /// place and indentation.
    pub fn replace(&mut self, element: usize, body: &str) {
        if self.removed.insert(element) {
            let start = self.elements[element].line_start;
            let end = self.elements[element].line_end;
            let indent = self.indent_of(element).to_owned();
            let mut text = String::new();
            for line in body.split_inclusive("\r\n") {
                text.push_str(&indent);
                text.push_str(line);
            }
            let seq = self.edits.len();
            self.edits.push((start, end, text, usize::MAX, seq));
        }
    }

    fn indent_of(&self, element: usize) -> &'a str {
        let element = &self.elements[element];
        &self.xml[element.line_start..element.open_start]
    }

    /// The root `<Form>` element of a managed-form XML document.
    pub fn root(&self) -> Result<usize, XmlEditError> {
        self.elements
            .iter()
            .position(|element| element.parent.is_none() && element.tag == "Form")
            .ok_or_else(|| XmlEditError::new("written form XML has no <Form> root"))
    }

    /// The lines between the opening and closing tags of `element`: its
    /// children as written, or empty for a self-closing element.
    pub fn inner_lines(&self, element: usize) -> &'a str {
        let element = &self.elements[element];
        if element.self_closing {
            return "";
        }
        let start = element
            .children
            .first()
            .map_or(element.close_line_start, |child| {
                self.elements[*child].line_start
            });
        &self.xml[start..element.close_line_start]
    }

    /// Whether an ancestor of `element` has tag `tag`.
    pub fn within(&self, element: usize, tag: &str) -> bool {
        let mut parent = self.elements[element].parent;
        while let Some(ancestor) = parent {
            if self.elements[ancestor].tag == tag {
                return true;
            }
            parent = self.elements[ancestor].parent;
        }
        false
    }

    pub fn direct_children(&self, parent: usize, tag: &str) -> Vec<usize> {
        self.elements[parent]
            .children
            .iter()
            .copied()
            .filter(|child| self.elements[*child].tag == tag && !self.removed.contains(child))
            .collect()
    }

    pub fn remove(&mut self, element: usize) {
        if self.removed.insert(element) {
            let start = self.elements[element].line_start;
            let end = self.elements[element].line_end;
            let seq = self.edits.len();
            self.edits
                .push((start, end, String::new(), usize::MAX, seq));
        }
    }

    /// Queues `body` (CRLF-terminated lines, relative indentation) to be
    /// inserted as a child of `parent` at the position determined by the child
    /// order passed to [`Self::finish_with_order`].
    pub fn insert_child(
        &mut self,
        parent: usize,
        tag: &str,
        body: &str,
    ) -> Result<(), XmlEditError> {
        self.inserts.push((parent, tag.to_owned(), body.to_owned()));
        Ok(())
    }

    /// Inserts `body` immediately after `element`, at its indentation.
    pub fn insert_after(&mut self, element: usize, body: &str) {
        let at = self.elements[element].line_end;
        let indent = self.indent_of(element).to_owned();
        let mut text = String::new();
        for line in body.split_inclusive("\r\n") {
            text.push_str(&indent);
            text.push_str(line);
        }
        let seq = self.edits.len();
        self.edits.push((at, at, text, 0, seq));
    }

    fn place_child<F>(
        &mut self,
        parent: usize,
        tag: &str,
        body: &str,
        child_order: &mut F,
    ) -> Result<(), XmlEditError>
    where
        F: FnMut(&str) -> Option<Cow<'static, [&'static str]>>,
    {
        let parent_tag = self.elements[parent].tag.clone();
        let order = match child_order(&parent_tag) {
            Some(order) => order,
            None if self.lenient => Cow::Borrowed(&[][..]),
            None => {
                return Err(XmlEditError::new(format!(
                    "no 2.21 child order is known for <{parent_tag}>"
                )));
            }
        };
        let rank = |name: &str| order.iter().position(|known| *known == name);
        let mut before = None;
        let mut new_rank = usize::MAX - 1;
        match rank(tag) {
            Some(known) => {
                new_rank = known;
                for &child in &self.elements[parent].children {
                    if self.removed.contains(&child) {
                        continue;
                    }
                    let child_tag = &self.elements[child].tag;
                    let child_rank = match rank(child_tag) {
                        Some(child_rank) => child_rank,
                        None if self.lenient => continue,
                        None => {
                            return Err(XmlEditError::new(format!(
                                "<{child_tag}> has no known place in <{parent_tag}>"
                            )));
                        }
                    };
                    if child_rank > new_rank {
                        before = Some(child);
                        break;
                    }
                }
            }
            None if self.lenient => {}
            None => {
                return Err(XmlEditError::new(format!(
                    "<{tag}> has no known place in <{parent_tag}>"
                )));
            }
        }
        let (at, indent) = match before {
            Some(child) => (
                self.elements[child].line_start,
                self.indent_of(child).to_owned(),
            ),
            None => {
                if self.elements[parent].self_closing {
                    return Err(XmlEditError::new(format!(
                        "cannot add <{tag}> to the empty <{parent_tag}>"
                    )));
                }
                (
                    self.elements[parent].close_line_start,
                    format!("{}\t", self.indent_of(parent)),
                )
            }
        };
        let mut text = String::new();
        for line in body.split_inclusive("\r\n") {
            text.push_str(&indent);
            text.push_str(line);
        }
        let seq = self.edits.len();
        self.edits.push((at, at, text, new_rank, seq));
        Ok(())
    }

    /// Applies all queued replacements, removals, and (in lenient mode) child
    /// insertions without an external child-order table.
    pub fn finish(self) -> Result<String, XmlEditError> {
        self.finish_with_order(|_| None)
    }

    /// Applies all queued edits, placing child insertions using `child_order`.
    pub fn finish_with_order<F>(mut self, mut child_order: F) -> Result<String, XmlEditError>
    where
        F: FnMut(&str) -> Option<Cow<'static, [&'static str]>>,
    {
        for (parent, tag, body) in std::mem::take(&mut self.inserts) {
            self.place_child(parent, &tag, &body, &mut child_order)?;
        }
        self.edits
            .sort_by_key(|(start, _, _, rank, seq)| (*start, *rank, *seq));
        let mut out = String::with_capacity(self.xml.len() + 1024);
        let mut cursor = 0;
        for (start, end, text, _, _) in &self.edits {
            if *start < cursor {
                return Err(XmlEditError::new("overlapping 2.21 form edits"));
            }
            out.push_str(&self.xml[cursor..*start]);
            out.push_str(text);
            cursor = *end;
        }
        out.push_str(&self.xml[cursor..]);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_preserve_inline_table_and_siblings() {
        let xml = "<Form><Table><DataPath>Rows</DataPath><ContextMenu/></Table></Form>";
        let mut edits = XmlEdits::new(xml).unwrap();
        edits.remove(2);
        edits.replace(3, "<ContextMenu id=\"2\"/>");
        assert_eq!(
            edits.finish().unwrap(),
            "<Form><Table><ContextMenu id=\"2\"/></Table></Form>"
        );
    }

    #[test]
    fn replaces_and_removes_elements_preserving_formatting() {
        let xml = "<Root>\r\n\t<A>1</A>\r\n\t<B>2</B>\r\n</Root>\r\n";
        let mut edits = XmlEdits::new(xml).expect("scan");
        edits.replace(1, "<A>10</A>\r\n");
        edits.remove(2);
        let rendered = edits.finish().expect("finish");
        assert_eq!(rendered, "<Root>\r\n\t<A>10</A>\r\n</Root>\r\n");
    }

    #[test]
    fn inserts_child_using_explicit_order() {
        let xml = "<Form>\r\n\t<AutoFillCheck>false</AutoFillCheck>\r\n</Form>\r\n";
        let mut edits = XmlEdits::new(xml).expect("scan");
        let root = edits.root().expect("root");
        edits
            .insert_child(
                root,
                "ChildItemsTitleLocation",
                "<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>\r\n",
            )
            .expect("queue");
        let rendered = edits
            .finish_with_order(|parent| {
                (parent == "Form").then_some(Cow::Borrowed(
                    &["ChildItemsTitleLocation", "AutoFillCheck"][..],
                ))
            })
            .expect("finish");
        assert_eq!(
            rendered,
            "<Form>\r\n\t<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>\r\n\t<AutoFillCheck>false</AutoFillCheck>\r\n</Form>\r\n"
        );
    }
}
