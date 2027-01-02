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
    names: &mut BTreeSet<String>,
    added: &mut Vec<u64>,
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
    let expected = format!("{name}{suffix}");
    if child.attributes().len() == 2
        && child.children().is_empty()
        && attr(child, "name") == Some(expected.as_str())
        && id > 0
        && attr(child, "id") == Some(id.to_string().as_str())
        && names.insert(expected.to_lowercase())
    {
        added.push(id);
        true
    } else {
        false
    }
}

fn order_properties(e: &XmlElement, children: &mut [XmlNode]) {
    // Values in the property bag are keyed by property, not by XML position.
    // Never reorder the controls themselves or a repeated field.
    if !matches!(
        e.name().raw(),
        "Form" | "LabelField" | "Button" | "Table" | "InputField" | "CheckBoxField"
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
        | ("LabelField" | "InputField" | "CheckBoxField" | "Table", Some("ReadOnly"))
        | ("Button", Some("DefaultButton")) => 1,
        ("Table", Some("DataPath")) => 2,
        ("InputField", Some("MultiLine")) => 2,
        ("LabelField", Some("Visible")) => 2,
        _ => 0,
    })
}

struct FormReadback {
    prior_tables: std::collections::BTreeMap<(String, String), u64>,
    anchors: std::collections::BTreeMap<usize, u64>,
    names: BTreeSet<String>,
    table_services: Vec<u64>,
    bars: Vec<u64>,
    legacy: bool,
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
                        ("CheckBoxField", "CheckBoxType") if self.legacy => {
                            scalar(e, name) == Some("Auto")
                        }
                        (_, "ExtendedTooltip" | "ContextMenu") => {
                            if kind == "Table"
                                && !self.legacy
                                && let Some(id) = self
                                    .prior_tables
                                    .get(&(attr(e, "id")?.to_owned(), attr(e, "name")?.to_owned()))
                            {
                                self.anchors.insert(self.table_services.len(), *id);
                            }
                            let ids = if kind == "CommandBar" {
                                &mut self.bars
                            } else {
                                &mut self.table_services
                            };
                            generated_service(e, c, &mut self.names, ids)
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

// An existing 2.21 table can retain a service range above a gap. The
// platform allocated command bar tips inline, whereas extension export
// allocates those tips after the tables. Only an active table with the same
// identity and a matching empty service can witness a non-contiguous range.
fn prior_table_ids(
    bytes: &[u8],
    max_id: u64,
) -> Option<std::collections::BTreeMap<(String, String), u64>> {
    let active = XmlReader::from_slice(bytes).ok()?;
    let root = active.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some(FORM)
        || attr(root, "version") != Some("2.21")
    {
        return None;
    }
    let mut tables = std::collections::BTreeMap::new();
    let mut bars = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        let kind = parent.name().raw();
        if matches!(
            kind,
            "BaseForm" | "Attributes" | "Parameters" | "Commands" | "CommandInterface"
        ) {
            continue;
        }
        pending.extend(elements(parent));
        if !matches!(kind, "Table" | "CommandBar") {
            continue;
        }
        let Some(tip) = elements(parent).find(|e| e.name().raw() == "ExtendedTooltip") else {
            continue;
        };
        let id = attr(tip, "id")?.parse::<u64>().ok()?;
        let name = attr(parent, "name")?;
        if id <= max_id
            || !tip.children().is_empty()
            || tip.attributes().len() != 2
            || attr(tip, "name") != Some(format!("{name}РасширеннаяПодсказка").as_str())
        {
            continue;
        }
        if kind == "CommandBar" {
            bars.insert(id);
        } else if tables
            .insert((attr(parent, "id")?.to_owned(), name.to_owned()), id)
            .is_some()
        {
            return None;
        }
    }
    for id in tables.values_mut() {
        *id = id.checked_sub(bars.range(..*id).count() as u64)?;
    }
    Some(tables)
}

fn compare_form(a: &[u8], b: &[u8], doc: bool, active: Option<&[u8]>) -> Option<bool> {
    let (left, right) = (
        XmlReader::from_slice(a).ok()?,
        XmlReader::from_slice(b).ok()?,
    );
    let (x, y) = (left.root(), right.root());
    let edition = attr(x, "version")?;
    if x.name().raw() != "Form"
        || namespace(x) != Some(FORM)
        || namespace(y) != Some(FORM)
        || !matches!(edition, "2.20" | "2.21" | "2.22")
    {
        return None;
    }
    let adopted = elements(x).any(|c| c.name().raw() == "BaseForm");
    let document = doc && adopted && matches!(edition, "2.21" | "2.22");
    let mut max_id = 0;
    let mut names = BTreeSet::new();
    let mut pending = vec![(x, 0, true, false)];
    let mut local_core = false;
    let mut bound_uses = true;
    while let Some((c, depth, controls, inherited_core)) = pending.pop() {
        if depth > 100 {
            return None;
        }
        // Command, parameter and attribute ids live in separate spaces.
        let controls = controls
            && !matches!(
                c.name().raw(),
                "Commands" | "Attributes" | "CommandInterface" | "Parameters"
            );
        if controls {
            if let Some(id) = attr(c, "id").and_then(|id| id.parse::<u64>().ok()) {
                max_id = max_id.max(id);
            }
            if let Some(name) = attr(c, "name") {
                names.insert(name.to_lowercase());
            }
        }
        let in_scope = binding(c, "v8").map_or(inherited_core, |uri| uri == CORE);
        local_core |= in_scope;
        if !in_scope
            && (c.name().raw().starts_with("v8:")
                || c.attributes().iter().any(|a| {
                    matches!(a.kind(), AttributeKind::Ordinary(q) if q.raw().starts_with("v8:"))
                        || a.value().contains("v8:")
                })
                || c.children().iter().any(|n| match n {
                    XmlNode::Text(t) => t.value().contains("v8:"),
                    XmlNode::CData(t) => t.value().contains("v8:"),
                    _ => false,
                }))
        {
            bound_uses = false;
        }
        pending.extend(elements(c).map(|e| (e, depth + 1, controls, in_scope)));
    }
    let mut rule = FormReadback {
        prior_tables: active
            .filter(|_| matches!(edition, "2.21" | "2.22"))
            .and_then(|bytes| prior_table_ids(bytes, max_id))
            .unwrap_or_default(),
        anchors: Default::default(),
        document,
        names,
        legacy: edition == "2.20",
        table_services: Vec::new(),
        bars: Vec::new(),
        instance: binding(y, "xsi") == Some(XSI),
        move_core: document
            && binding(x, "v8").is_none()
            && binding(y, "v8") == Some(CORE)
            && local_core
            && bound_uses,
    };
    let bars = project_table_bars(x);
    let x = bars.as_ref().unwrap_or(x);
    let completed = normalized(x, x, Some(y), edition, true, false, ("", 0, adopted));
    let projected = rule.project(&completed, Some(y), None, true, 0)?;
    let actual = rule.project(y, Some(&completed), None, false, 0)?;
    // The form writer fills the table services first. Extension export
    // assigns the remaining command bar tooltips in a separate pass.
    for (pos, id) in rule.table_services.into_iter().chain(rule.bars).enumerate() {
        if id <= max_id || (id != max_id.checked_add(1)? && rule.anchors.get(&pos) != Some(&id)) {
            return Some(false);
        }
        max_id = id;
    }
    Some(documents_equal(
        &left.with_root(projected),
        &right.with_root(actual),
    ))
}

pub fn extension_form_equal(a: &[u8], b: &[u8], doc: bool) -> bool {
    compare_form(a, b, doc, None).unwrap_or(false)
}

pub fn extension_form_with_active_equal(a: &[u8], b: &[u8], doc: bool, active: &[u8]) -> bool {
    compare_form(a, b, doc, Some(active)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn form(content: &str) -> Vec<u8> {
        format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><ChildItems>{content}</ChildItems></Form>"#).into_bytes()
    }
    #[test]
    fn existing_service_range_requires_the_same_active_table() {
        let table = |name: &str, suffix: &str, id: u64| {
            form(&format!(
                r#"<Table name="{name}" id="1"><ExtendedTooltip name="{name}{suffix}" id="{id}"/></Table>"#
            ))
        };
        let source = form(r#"<Table name="T" id="1"/>"#);
        let active = table("T", "РасширеннаяПодсказка", 15);
        let result = table("T", "ExtendedTooltip", 15);
        assert!(extension_form_with_active_equal(
            &source, &result, false, &active
        ));
        assert!(!extension_form_equal(&source, &result, false));
        assert!(!extension_form_with_active_equal(
            &source,
            &table("T", "ExtendedTooltip", 16),
            false,
            &active
        ));
        assert!(!extension_form_with_active_equal(
            &source,
            &result,
            false,
            &table("Other", "РасширеннаяПодсказка", 15)
        ));
    }
    #[test]
    fn checkbox_default_is_edition_specific_and_keeps_the_value() {
        let make = |version: &str, contents: &str| {
            String::from_utf8(form(&format!(
                r#"<CheckBoxField name="A" id="1">{contents}</CheckBoxField>"#
            )))
            .unwrap()
            .replace("2.21", version)
            .into_bytes()
        };
        let old = "<Title>A</Title><ReadOnly>true</ReadOnly>";
        let new = "<ReadOnly>true</ReadOnly><Title>A</Title><CheckBoxType>Auto</CheckBoxType>";
        assert!(extension_form_equal(
            &make("2.20", old),
            &make("2.20", new),
            false
        ));
        assert!(!extension_form_equal(
            &make("2.21", old),
            &make("2.21", new),
            false
        ));
        assert!(!extension_form_equal(
            &make("2.20", old),
            &make("2.20", &new.replace("Auto", "Tumbler")),
            false
        ));
    }
    #[test]
    fn generated_services_require_fresh_names_and_allocated_ids() {
        let make = |name: &str, extra: &str| {
            form(&format!(
                r#"<CommandBar name="T" id="1">{extra}<ChildItems><LabelField name="{name}" id="2"/></ChildItems></CommandBar>"#
            ))
        };
        let service = r#"<ExtendedTooltip name="TРасширеннаяПодсказка" id="3"/>"#;
        assert!(extension_form_equal(
            &make("B", ""),
            &make("B", service),
            false
        ));
        assert!(!extension_form_equal(
            &make("B", ""),
            &make("B", &service.replace('3', "99")),
            false
        ));
        let collision = "TРасширеннаяПодсказка";
        assert!(!extension_form_equal(
            &make(collision, ""),
            &make(collision, service),
            false
        ));
    }
    #[test]
    fn moving_local_bindings_must_not_resolve_an_unbound_qname() {
        let make = |decl: &str, local: &str, other: &str| {
            format!(r#"<Form xmlns="{FORM}" xmlns:xsi="{XSI}" version="2.21"{decl}><Type><v8:Type{local}>A</v8:Type></Type>{other}<BaseForm version="2.21"/></Form>"#).into_bytes()
        };
        let decl = format!(r#" xmlns:v8="{CORE}""#);
        for (other, ok) in [
            ("", true),
            (r#"<Other xsi:type="v8:TypeDescription"/>"#, false),
            ("<Other> v8:TypeDescription</Other>", false),
        ] {
            assert_eq!(
                extension_form_equal(&make("", &decl, other), &make(&decl, "", other), true),
                ok
            );
        }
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
