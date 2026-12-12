//! Canonical form properties in an extension readback.
use super::*;
use std::collections::BTreeSet;
const CORE: &str = "http://v8.1c.ru/8.1/data/core";
const FORM: &str = "http://v8.1c.ru/8.3/xcf/logform";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

fn binding<'a>(e: &'a XmlElement, prefix: &str) -> Option<&'a str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Namespace(Some(p)) if p == prefix => Some(a.value()),
        _ => None,
    })
}

fn blank(n: &XmlNode) -> bool {
    matches!(n,XmlNode::Text(t) if t.value().bytes().all(|c|c.is_ascii_whitespace()))
}

fn simple(e: &XmlElement) -> bool {
    e.children()
        .iter()
        .all(|n| matches!(n, XmlNode::Element(_)) || blank(n))
}

fn generated_service(
    parent: &XmlElement,
    child: &XmlElement,
    ids: &BTreeSet<u64>,
    added: &mut BTreeSet<u64>,
) -> bool {
    let tag = child.name().raw();
    let kind = parent.name().raw();
    let Some(name) = attr(parent, "name").filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(id) = attr(child, "id").and_then(|s| s.parse::<u64>().ok()) else {
        return false;
    };
    let addition = ibcmd_schema::form_source_defaults::IMPLICIT_TABLE_ADDITIONS
        .iter()
        .any(|(t, _, _)| *t == kind);
    let suffix = match (kind, tag) {
        ("CommandBar", "ExtendedTooltip") => "РасширеннаяПодсказка",
        ("Table", "ExtendedTooltip") => "ExtendedTooltip",
        (_, "ExtendedTooltip" | "ContextMenu") if addition => tag,
        _ => return false,
    };
    child.attributes().len() == 2
        && child.children().is_empty()
        && attr(child, "name") == Some(format!("{name}{suffix}").as_str())
        && id > 0
        && !ids.contains(&id)
        && added.insert(id)
}

fn order_properties(e: &XmlElement, children: &mut [XmlNode]) {
    // Values in the property bag are keyed by property, not by XML position.
    // Never reorder the controls themselves or a repeated field.
    if !matches!(
        e.name().raw(),
        "Form" | "LabelField" | "Button" | "Table" | "InputField"
    ) || !simple(e)
    {
        return;
    }
    let mut names = BTreeSet::new();
    if !elements(e).all(|c| names.insert(c.name().raw())) {
        return;
    }
    fn key(n: &XmlNode) -> Option<&str> {
        if let XmlNode::Element(e) = n {
            Some(e.name().raw())
        } else {
            None
        }
    }
    children.sort_by_key(|node| match (e.name().raw(), key(node)) {
        ("Form", Some("AutoTitle"))
        | ("LabelField" | "InputField", Some("ReadOnly"))
        | ("Button", Some("DefaultButton"))
        | ("Table", Some("DataPath")) => 1,
        ("InputField", Some("MultiLine")) => 2,
        _ => 0,
    })
}

struct FormReadback {
    ids: BTreeSet<u64>,
    added: BTreeSet<u64>,
    document: bool,
    instance: bool,
    move_core: bool,
}

impl FormReadback {
    fn project(
        &mut self,
        e: &XmlElement,
        other: Option<&XmlElement>,
        table: Option<&str>,
        source: bool,
        depth: usize,
    ) -> Option<XmlElement> {
        if depth > 100
            || attr(e, "xml:space").is_some()
            || (depth > 0 && namespace(e).is_some())
            || (depth > 0 && binding(e, "xsi").is_some())
        {
            return None;
        }
        let kind = e.name().raw();
        let mut children = Vec::new();
        let mut seen = BTreeSet::new();
        for n in e.children() {
            let XmlNode::Element(c) = n else {
                children.push(n.clone());
                continue;
            };
            let name = c.name().raw();
            let peer = counterpart(c, other);
            if let Some(other) = other
                && !elements(other).any(|p| p.name() == c.name())
                && seen.insert(name)
            {
                let omit = if source {
                    match (kind, name) {
                        ("UsualGroup" | "Form" | "BaseForm", "ChildItems") => {
                            c.attributes().is_empty() && c.children().iter().all(blank)
                        }
                        ("Table", "SelectionMode") => scalar(e, name) == Some("MultiRow"),
                        ("Table", "ChangeRowSet") => scalar(e, name) == Some("true"),
                        _ => false,
                    }
                } else {
                    match (kind, name) {
                        ("Form" | "BaseForm", "AutoTime") if self.document && depth <= 1 => {
                            scalar(e, name) == Some("CurrentOrLast")
                        }
                        ("Form" | "BaseForm", "UsePostingMode") if self.document && depth <= 1 => {
                            scalar(e, name) == Some("Auto")
                        }
                        ("Form" | "BaseForm", "RepostOnWrite") if self.document && depth <= 1 => {
                            scalar(e, name) == Some("true")
                        }
                        ("Table", "RowFilter") => {
                            self.instance
                                && c.children().is_empty()
                                && c.attributes().len() == 1
                                && attr(c, "xsi:nil") == Some("true")
                        }
                        (_, "ExtendedTooltip" | "ContextMenu") => {
                            generated_service(e, c, &self.ids, &mut self.added)
                        }
                        (_, "AdditionSource") => {
                            table.is_some()
                                && c.attributes().is_empty()
                                && simple(c)
                                && elements(c).count() == 2
                                && scalar(c, "Item") == table
                                && ibcmd_schema::form_source_defaults::IMPLICIT_TABLE_ADDITIONS
                                    .iter()
                                    .any(|(tag, _, typ)| {
                                        *tag == kind && scalar(c, "Type") == Some(*typ)
                                    })
                        }
                        _ => false,
                    }
                };
                if omit {
                    continue;
                }
            }
            let table_name = if kind == "Table" {
                attr(e, "name")
            } else {
                None
            };
            children.push(XmlNode::Element(self.project(
                c,
                peer,
                table_name,
                source,
                depth + 1,
            )?));
        }
        if elements(e).next().is_some() && children.iter().all(blank) {
            children.clear()
        }
        order_properties(e, &mut children);
        let mut attributes = e.attributes().to_vec();
        if self.move_core {
            if binding(e, "v8").is_some_and(|uri| uri != CORE) {
                return None;
            }
            attributes.retain(|a| !matches!(a.kind(),AttributeKind::Namespace(Some(p)) if p=="v8"));
            if depth == 0 {
                attributes.push(Attribute::namespace(Some("v8".into()), CORE))
            }
        }
        if source
            && self.document
            && kind == "BaseForm"
            && depth == 1
            && attr(e, "version").is_none()
        {
            attributes.push(Attribute::ordinary(QName::new("version").ok()?, "2.21"))
        }
        Some(XmlElement::with_parts(
            e.name().clone(),
            attributes,
            children,
        ))
    }
}

fn compare_form(a: &[u8], b: &[u8], doc: bool) -> Option<bool> {
    let (left, right) = (
        XmlReader::from_slice(a).ok()?,
        XmlReader::from_slice(b).ok()?,
    );
    let (x, y) = (left.root(), right.root());
    let edition = attr(x, "version")?;
    if x.name().raw() != "Form"
        || namespace(x) != Some(FORM)
        || namespace(y) != Some(FORM)
        || !matches!(edition, "2.20" | "2.21")
    {
        return None;
    }
    let adopted = elements(x).any(|c| c.name().raw() == "BaseForm");
    let document = doc && adopted && edition == "2.21";
    let mut ids = BTreeSet::new();
    let mut pending = vec![(x, 0, true)];
    while let Some((c, depth, controls)) = pending.pop() {
        if depth > 100 {
            return None;
        }
        // Command, parameter and attribute ids live in separate spaces.
        let controls = controls
            && !matches!(
                c.name().raw(),
                "Commands" | "Attributes" | "CommandInterface" | "Parameters"
            );
        if controls && let Some(id) = attr(c, "id").and_then(|id| id.parse::<u64>().ok()) {
            ids.insert(id);
        }
        pending.extend(elements(c).map(|e| (e, depth + 1, controls)));
    }
    let mut rule = FormReadback {
        document,
        ids,
        added: BTreeSet::new(),
        instance: binding(y, "xsi") == Some(XSI),
        move_core: document
            && binding(x, "v8").is_none()
            && binding(y, "v8") == Some(CORE)
            && !std::str::from_utf8(a).ok()?.contains(">v8:"),
    };
    let completed = normalized(x, Some(y), edition, true, false, ("", 0, adopted));
    let projected = rule.project(&completed, Some(y), None, true, 0)?;
    let actual = rule.project(y, Some(&completed), None, false, 0)?;
    Some(documents_equal(
        &left.with_root(projected),
        &right.with_root(actual),
    ))
}

pub fn extension_form_equal(a: &[u8], b: &[u8], doc: bool) -> bool {
    compare_form(a, b, doc).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn form(content: &str) -> Vec<u8> {
        format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><ChildItems>{content}</ChildItems></Form>"#).into_bytes()
    }
    #[test]
    fn extension_form_preserves_values_and_control_order() {
        let left =
            r#"<LabelField id="1" name="X"><Title>A</Title><ReadOnly>true</ReadOnly></LabelField>"#;
        let right =
            r#"<LabelField id="1" name="X"><ReadOnly>true</ReadOnly><Title>A</Title></LabelField>"#;
        assert!(extension_form_equal(&form(left), &form(right), false));
        assert!(!extension_form_equal(
            &form(left),
            &form(&right.replace("true", "false")),
            false
        ));
        assert!(!extension_form_equal(
            &form(left),
            &form(&right.replace("<ReadOnly>true</ReadOnly>", "")),
            false
        ));
        assert!(!extension_form_equal(
            &form(&format!("{left}<Button/>")),
            &form(&format!("<Button/>{right}")),
            false
        ));
    }
    #[test]
    fn extension_tables_admit_only_exact_defaults() {
        let make = |p: &str| {
            form(&format!(
                r#"<Table name="A" id="1">{p}<ChildItems><InputField id="2" name="F"/></ChildItems></Table>"#
            ))
        };
        let defaults = "<SelectionMode>MultiRow</SelectionMode><ChangeRowSet>true</ChangeRowSet>";
        assert!(extension_form_equal(&make(defaults), &make(""), false));
        assert!(!extension_form_equal(
            &make(&defaults.replace("MultiRow", "SingleRow")),
            &make(""),
            false
        ));
        assert!(!extension_form_equal(
            &make(&defaults.replace("true", "false")),
            &make(""),
            false
        ));
    }
}
