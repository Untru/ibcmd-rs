//! Form overlay is a full readback check. Unlike import projections it may
//! neither discard a handler nor reorder a set to explain a difference.
use super::{attributes, indentation, preserve_space, used_prefixes};
use crate::source_defaults::{DYNAMIC_LIST_DEFAULTS, attr, elements, scalar};
use crate::{XmlElement, XmlNode, XmlReader};
use std::collections::BTreeMap;

fn dynamic_list(root: &XmlElement, table: &XmlElement) -> bool {
    scalar(table, "DataPath").is_some_and(|path| {
        elements(root)
            .filter(|n| n.name().raw() == "Attributes")
            .flat_map(elements)
            .any(|a| {
                a.name().raw() == "Attribute"
                    && attr(a, "name") == Some(path)
                    && elements(a).any(|ty| {
                        ty.name().raw() == "Type"
                            && scalar(ty, "v8:Type") == Some("cfg:DynamicList")
                    })
            })
    })
}

fn default_value(root: &XmlElement, owner: &XmlElement, key: &str) -> Option<&'static str> {
    let tag = owner.name().raw();
    if !std::ptr::eq(owner, root) && (attr(owner, "name").is_none() || attr(owner, "id").is_none())
    {
        return None;
    }
    if tag == "Table"
        && let Some((_, value)) = DYNAMIC_LIST_DEFAULTS.iter().find(|(name, _)| *name == key)
        && dynamic_list(root, owner)
    {
        return Some(*value);
    }
    // 2.21 introduced a different grouping enumeration. The 2.20
    // omission probe cannot establish its default.
    if key == "Group" && attr(root, "version") == Some("2.21") {
        return None;
    }
    ibcmd_form_schema::form_overlay_default(tag, key)
}

/// Reduce the input to the range writer only. Always compare its output
/// with the complete, original XML. Retain the attribute and command indexes
/// needed by bindings and the root flag whose omission resets it.
pub struct FormOverlayInput {
    pub xml: Vec<u8>,
    pub unchanged_attributes: bool,
    pub unchanged_commands: bool,
}

pub fn form_overlay_patch_input(requested: &[u8], stored: &[u8]) -> Option<FormOverlayInput> {
    use crate::edits::XmlEdits;
    let mut input = XmlEdits::new(std::str::from_utf8(requested).ok()?).ok()?;
    let base = XmlEdits::new(std::str::from_utf8(stored).ok()?).ok()?;
    let root = input.root().ok()?;
    let before = base.root().ok()?;
    let mut removed = Vec::new();
    let mut unchanged_attributes = false;
    let mut unchanged_commands = false;
    for &i in &input.elements[root].children {
        let item = &input.elements[i];
        if item.tag == "ReadOnly" {
            continue;
        }
        if let [old] = base.direct_children(before, &item.tag).as_slice() {
            let prior = &base.elements[*old];
            let a = &input.xml[item.open_start..item.line_end];
            let b = &base.xml[prior.open_start..prior.line_end];
            if a.trim_end() == b.trim_end() {
                match item.tag.as_str() {
                    "Attributes" => unchanged_attributes = true,
                    "Commands" => unchanged_commands = true,
                    _ => removed.push(i),
                }
            }
        }
    }
    // The XML parser for typed, non-default enums rejects the explicit
    // default spelling. A complete table writes these defaults on omission.
    for (i, item) in input.elements.iter().enumerate() {
        let Some(parent) = item.parent else { continue };
        if input.elements[parent].tag != "Table"
            || item.self_closing
            || !item.children.is_empty()
            || item.tag == "Representation"
            || input.within(i, "BaseForm")
        {
            continue;
        }
        let Some(default) = ibcmd_form_schema::form_overlay_default("Table", &item.tag) else {
            continue;
        };
        let source = &input.xml[item.open_start..item.line_end];
        if source.trim_end() == format!("<{0}>{default}</{0}>", item.tag)
            && !removed.iter().any(|&ancestor| {
                input.elements[ancestor].open_start < item.open_start
                    && input.elements[ancestor].line_end >= item.line_end
            })
        {
            removed.push(i);
        }
    }
    if removed.is_empty() && !unchanged_attributes && !unchanged_commands {
        return None;
    }
    for i in removed {
        input.remove(i);
    }
    Some(FormOverlayInput {
        xml: input.finish().ok()?.into_bytes(),
        unchanged_attributes,
        unchanged_commands,
    })
}

enum Part<'a> {
    Element(&'a XmlElement),
    Text(String),
}

fn parts<'a>(root: &XmlElement, parent: &'a XmlElement, preserve: bool) -> Vec<Part<'a>> {
    let mut counts = BTreeMap::new();
    for e in elements(parent) {
        *counts.entry(e.name().raw()).or_insert(0usize) += 1;
    }
    let structural = !preserve && indentation(parent.children());
    let mut out = Vec::new();
    for node in parent.children() {
        let text = match node {
            XmlNode::Element(e) => {
                let key = e.name().raw();
                if counts[key] == 1 && e.attributes().is_empty() {
                    if parent.name().raw() == "Form"
                        && matches!(key, "Attributes" | "ChildItems" | "Commands")
                        && e.children().is_empty()
                    {
                        continue;
                    }
                    if let [XmlNode::Text(t)] = e.children()
                        && default_value(root, parent, key) == Some(t.value())
                    {
                        continue;
                    }
                }
                out.push(Part::Element(e));
                continue;
            }
            XmlNode::Text(t) if !structural => t.value(),
            XmlNode::CData(t) => t.value(),
            _ => continue,
        };
        let text = lines(text);
        if let Some(Part::Text(previous)) = out.last_mut() {
            previous.push_str(&text);
        } else {
            out.push(Part::Text(text));
        }
    }
    out
}

fn lines(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

fn label(e: &XmlElement) -> String {
    let tag = e.name().raw();
    attr(e, "name").map_or_else(|| tag.to_owned(), |name| format!("{tag}[name={name:?}]"))
}

fn value(part: Option<&Part<'_>>) -> String {
    match part {
        None => "<omitted>".to_owned(),
        Some(Part::Text(t)) => t.clone(),
        Some(Part::Element(e)) => match e.children() {
            [XmlNode::Text(t)] => lines(t.value()),
            [XmlNode::CData(t)] => lines(t.value()),
            _ => label(e),
        },
    }
}

fn mismatch(path: &str, requested: &str, actual: &str) -> String {
    format!("Form overlay readback at {path}: requested {requested:?}, resulting {actual:?}")
}

/// A semantic difference between the two ordered trees. A malformed document is
/// always a difference. Keep significant scalar whitespace and child order.
pub fn form_overlay_difference(requested: &[u8], resulting: &[u8]) -> Option<String> {
    let Ok(a) = XmlReader::from_slice(requested) else {
        return Some(mismatch("Form", "invalid XML", "uncomparable"));
    };
    let Ok(b) = XmlReader::from_slice(resulting) else {
        return Some(mismatch("Form", "valid XML", "invalid XML"));
    };
    let used = used_prefixes(a.root(), b.root());
    let mut stack = vec![(a.root(), b.root(), String::new(), false)];
    while let Some((x, y, parent, inherited)) = stack.pop() {
        let path = format!("{parent}/{}", label(x));
        if x.name() != y.name() {
            return Some(mismatch(&path, &label(x), &label(y)));
        }
        let left: BTreeMap<_, _> = attributes(x, &used).into_iter().collect();
        let right: BTreeMap<_, _> = attributes(y, &used).into_iter().collect();
        if left != right {
            for key in left.keys().chain(right.keys()) {
                let l = left.get(key).map(|v| lines(v));
                let r = right.get(key).map(|v| lines(v));
                if l != r {
                    return Some(mismatch(
                        &format!("{path}/@{}", key.trim_start_matches("a:")),
                        l.as_deref().unwrap_or("<omitted>"),
                        r.as_deref().unwrap_or("<omitted>"),
                    ));
                }
            }
        }
        let preserve = preserve_space(x, inherited);
        let (l, r) = (parts(a.root(), x, preserve), parts(b.root(), y, preserve));
        let start = stack.len();
        for i in 0..l.len().max(r.len()) {
            match (l.get(i), r.get(i)) {
                (Some(Part::Element(u)), Some(Part::Element(v))) if u.name() == v.name() => {
                    stack.push((*u, *v, path.clone(), preserve));
                }
                (Some(Part::Text(u)), Some(Part::Text(v))) if u == v => {}
                _ => {
                    let (mut p, mut q) = (l.get(i), r.get(i));
                    if let (Some(Part::Element(u)), Some(Part::Element(v))) = (p, q) {
                        if !r
                            .iter()
                            .any(|n| matches!(n,Part::Element(e) if e.name() == u.name()))
                        {
                            q = None;
                        } else if !l
                            .iter()
                            .any(|n| matches!(n,Part::Element(e) if e.name() == v.name()))
                        {
                            p = None;
                        } else {
                            return Some(mismatch(
                                &format!("{path}/child[{}]", i + 1),
                                &label(u),
                                &label(v),
                            ));
                        }
                    }
                    let mut wanted = value(p);
                    let mut actual = value(q);
                    let at = match p.or(q) {
                        Some(Part::Element(e)) => {
                            let key = e.name().raw();
                            if p.is_none()
                                && let Some(default) = default_value(a.root(), x, key)
                            {
                                wanted = format!("{default} (omitted)");
                            }
                            if q.is_none()
                                && let Some(default) = default_value(b.root(), y, key)
                            {
                                actual = format!("{default} (omitted)");
                            }
                            format!("{path}/{}", label(e))
                        }
                        _ => path,
                    };
                    return Some(mismatch(&at, &wanted, &actual));
                }
            }
        }
        stack[start..].reverse();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::form_overlay_difference as diff;
    #[test]
    fn defaults_are_scoped_and_children_stay_ordered() {
        let form = b"<Form><ChildItems><Table id='1' name='Rows'/><Button id='2' name='Go'/></ChildItems></Form>";
        let explicit = b"<Form>\r\n<ChildItems><Table name='Rows' id='1'><ChangeRowOrder>true</ChangeRowOrder><MinWidth>0</MinWidth></Table><Button name='Go' id='2'/></ChildItems><Attributes/></Form>";
        assert_eq!(diff(form, explicit), None);
        assert_eq!(diff(explicit, form), None);
        let reversed = b"<Form><ChildItems><Button id='2' name='Go'/><Table id='1' name='Rows'/></ChildItems></Form>";
        assert!(diff(form, reversed).unwrap().contains("Button"));
        assert!(
            diff(
                b"<Form><Other><MinWidth>0</MinWidth></Other></Form>",
                b"<Form><Other/></Form>"
            )
            .unwrap()
            .contains("MinWidth")
        );
        assert!(diff(b"<Form><X>a\r\nb</X></Form>", b"<Form><X>a\nb</X></Form>").is_none());
    }
}
