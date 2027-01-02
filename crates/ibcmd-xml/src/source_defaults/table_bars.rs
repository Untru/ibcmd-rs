//! Source-side projection of the two XML properties stored by a revision 73 table.
use super::{QName, XmlElement, XmlNode, attr, elements, namespace, scalar};
use ibcmd_form_schema::{FormFieldSchema, TableCommandBar, is_form_child_item_xml_tag};

const FORM: &str = "http://v8.1c.ru/8.3/xcf/logform";
const LOCATION: &str = "CommandBarLocation";
const SHOWN: &str = "ShowCommandBar";

pub(crate) fn project_table_bars(root: &XmlElement) -> Option<XmlElement> {
    let version = attr(root, "version")?;
    if root.name().raw() != "Form"
        || namespace(root) != Some(FORM)
        || !matches!(version, "2.21" | "2.22")
    {
        return None;
    }
    project(root, "", version, 0)
}

// Stay in the form's control tree. Embedded documents and other XML vocabularies
// may contain identically named elements.
fn project(e: &XmlElement, parent: &str, version: &str, depth: usize) -> Option<XmlElement> {
    if depth > 100 || namespace(e).is_some_and(|ns| ns != FORM) || attr(e, "xml:space").is_some() {
        return None;
    }
    let tag = e.name().raw();
    let mut children = None;
    for (i, node) in e.children().iter().enumerate() {
        let XmlNode::Element(child) = node else {
            continue;
        };
        let name = child.name().raw();
        let control = match (tag, name) {
            ("Form", "BaseForm") => attr(child, "version").is_none_or(|v| v == version),
            ("ChildItems", FormFieldSchema::REPRESENTABLE) => version == "2.22",
            ("ChildItems", _) => is_form_child_item_xml_tag(name),
            (_, "ChildItems" | "Table") => true,
            _ => false,
        };
        if control && let Some(updated) = project(child, tag, version, depth + 1) {
            children.get_or_insert_with(|| e.children().to_vec())[i] = XmlNode::Element(updated);
        }
    }
    if tag == "Table" {
        let parent = match parent {
            FormFieldSchema::REPRESENTABLE => FormFieldSchema::DOCUMENT_CODEC,
            tag => tag,
        };
        project_bar(e, parent, &mut children);
    }
    children.map(|nodes| e.with_children(nodes))
}

fn project_bar(table: &XmlElement, parent: &str, children: &mut Option<Vec<XmlNode>>) {
    let location = scalar(table, LOCATION);
    let shown = scalar(table, SHOWN);
    // A duplicate, qualified or malformed property is not an omission.
    if elements(table).any(|child| match child.name().local() {
        LOCATION => location.is_none() || child.name().raw() != LOCATION,
        SHOWN => shown.is_none() || child.name().raw() != SHOWN,
        _ => false,
    }) {
        return;
    }
    let Ok(bar) = TableCommandBar::from_xml(Some(parent), location, shown) else {
        return;
    };
    for (name, before, after) in [
        (LOCATION, location, bar.location),
        (SHOWN, shown, bar.shown_xml()),
    ] {
        if before == after {
            continue;
        }
        let nodes = children.get_or_insert_with(|| table.children().to_vec());
        let position = nodes
            .iter()
            .position(|n| matches!(n, XmlNode::Element(e) if e.name().raw() == name));
        if let Some(i) = position {
            nodes.remove(i);
        }
        if let Some(value) = after {
            let at = position.unwrap_or_else(|| insertion_index(nodes, name));
            nodes.insert(
                at,
                XmlNode::Element(XmlElement::with_parts(
                    QName::new(name).expect("table property"),
                    vec![],
                    vec![XmlNode::text(value)],
                )),
            );
        }
    }
}

fn insertion_index(nodes: &[XmlNode], property: &str) -> usize {
    let order = crate::import_forms::modern_child_order("Table").expect("table property order");
    let rank = |name: &str| order.iter().position(|&field| field == name);
    let target = rank(property).expect("table command bar property");
    nodes
        .iter()
        .position(|node| {
            matches!(node, XmlNode::Element(e) if rank(e.name().raw()).is_some_and(|r| r > target))
        })
        .unwrap_or(nodes.len())
}

#[cfg(test)]
mod tests {
    use super::FORM;
    use crate::source_defaults::form_source_input_equal;

    fn form(version: &str, contents: &str) -> String {
        format!(
            r#"<Form xmlns="{FORM}" version="{version}"><ChildItems>{contents}</ChildItems></Form>"#
        )
    }

    #[test]
    fn only_direct_field_tables_acquire_visibility() {
        let table = r#"<Table name="Grid" id="2"></Table>"#;
        for (version, control, matches) in [
            ("2.21", table.to_owned(), false),
            (
                "2.22",
                format!("<InputField><ChildItems>{table}</ChildItems></InputField>"),
                false,
            ),
            (
                "2.20",
                format!("<GanttChartField>{table}</GanttChartField>"),
                false,
            ),
            (
                "2.22",
                format!("<RepresentableDocumentField>{table}</RepresentableDocumentField>"),
                true,
            ),
            (
                "2.21",
                format!("<ChartField xmlns='urn:foreign'>{table}</ChartField>"),
                false,
            ),
            ("2.21", format!("<ChartField>{table}</ChartField>"), true),
        ] {
            let source = form(version, &control);
            let back = source.replace("</Table>", "<ShowCommandBar>auto</ShowCommandBar></Table>");
            assert_eq!(
                form_source_input_equal(source.as_bytes(), back.as_bytes()),
                matches,
                "{source}"
            );
        }
    }

    #[test]
    fn table_bar_location_follows_explicit_visibility_without_masking_edits() {
        let make = |location: &str, visibility: &str| {
            let location = if location.is_empty() {
                String::new()
            } else {
                format!("<CommandBarLocation>{location}</CommandBarLocation>")
            };
            form(
                "2.21",
                &format!(
                    r#"<Table name="Grid" id="1">{location}<DataPath>Rows</DataPath><ShowCommandBar>{visibility}</ShowCommandBar></Table>"#
                ),
            )
        };
        for (location, visibility, stored) in [
            ("None", "true", "Top"),
            ("", "true", "Top"),
            ("", "false", "None"),
            ("Bottom", "auto", ""),
            ("Top", "auto", ""),
        ] {
            let source = make(location, visibility);
            let same = |back: &str| form_source_input_equal(source.as_bytes(), back.as_bytes());
            assert!(same(&make(stored, visibility)));
            assert!(!same(&make(stored, "other")));
            assert!(!same(&make("Bottom", visibility)));
        }
    }
}
