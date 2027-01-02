//! Source-side projection of revision 73 table command bars.
use super::{QName, XmlElement, XmlNode, attr, elements, namespace, scalar};
use crate::metadata::PackageIntent;
use crate::{LexicalPolicy, XmlReader, XmlWriter};
use ibcmd_form_schema::{FormFieldSchema, TableCommandBar, is_form_child_item_xml_tag};
use ibcmd_schema::metadata_record_upgrades::ConfigurationScriptVariant;

const FORM: &str = "http://v8.1c.ru/8.3/xcf/logform";
const LOCATION: &str = "CommandBarLocation";
const SHOWN: &str = "ShowCommandBar";

fn modern_form_version(root: &XmlElement) -> Option<&str> {
    let version = attr(root, "version")?;
    if root.name().raw() != "Form"
        || namespace(root) != Some(FORM)
        || !matches!(version, "2.21" | "2.22")
    {
        return None;
    }
    Some(version)
}

pub(crate) fn project_table_bars(root: &XmlElement) -> Option<XmlElement> {
    project(root, "", modern_form_version(root)?, 0, &mut |_| None)
}

/// A local table name needs only the script language. No configuration
/// identity or inherited declarations are inferred from an extension.
pub fn table_bar_script(bytes: &[u8]) -> Option<(PackageIntent, ConfigurationScriptVariant)> {
    let xml = XmlReader::from_slice(bytes).ok()?;
    let intent = crate::metadata::inspect_package_intent(&xml).ok()??;
    if !matches!(
        intent,
        PackageIntent::Configuration | PackageIntent::Extension
    ) {
        return None;
    }
    let configuration = elements(xml.root()).next()?;
    let properties = elements(configuration).find(|e| e.name().raw() == "Properties")?;
    Some((
        intent,
        ConfigurationScriptVariant::from_metadata_name(scalar(properties, "ScriptVariant")?)?,
    ))
}

/// Derive anonymous bars solely from the fresh source and its configuration.
pub fn project_generated_table_bars(
    expected: &[u8],
    configuration: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    generated_bars(expected, configuration, PackageIntent::Configuration)
}

/// The caller verifies that the extension owns the form.
pub fn project_extension_table_bars(
    expected: &[u8],
    configuration: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    generated_bars(expected, configuration, PackageIntent::Extension)
}

fn generated_bars(
    expected: &[u8],
    configuration: impl FnOnce() -> Option<Vec<u8>>,
    package: PackageIntent,
) -> Option<Vec<u8>> {
    let xml = XmlReader::from_slice(expected).ok()?;
    let root = xml.root();
    let version = modern_form_version(root)?;
    let mut configuration = Some(configuration);
    let mut numbering = None;
    let mut generate = |table: &XmlElement| {
        if elements(table).any(|e| e.name().local() == "AutoCommandBar")
            || !elements(table).any(|e| {
                e.name().raw() == "ContextMenu" && namespace(e).is_none_or(|ns| ns == FORM)
            })
        {
            return None;
        }
        let table_name = attr(table, "name").filter(|s| !s.is_empty())?;
        attr(table, "id")?.parse::<u64>().ok()?;
        if let Some(read) = configuration.take() {
            let (intent, script) = table_bar_script(&read()?)?;
            if intent != package {
                return None;
            }
            numbering = Some((script, super::max_item_id(root, true)?));
        }
        let (script, id) = numbering.as_mut()?;
        let name = ibcmd_schema::form_source_defaults::implicit_table_bar_name(table_name, *script);
        super::service("AutoCommandBar", &name, id, Vec::new())
    };
    let projected = project(root, "", version, 0, &mut generate)?;
    numbering?;
    XmlWriter::to_vec(&xml.with_root(projected), LexicalPolicy::Preserve).ok()
}

// Stay in the form's control tree. Embedded documents and other XML vocabularies
// may contain identically named elements.
fn project(
    e: &XmlElement,
    parent: &str,
    version: &str,
    depth: usize,
    generate: &mut impl FnMut(&XmlElement) -> Option<XmlNode>,
) -> Option<XmlElement> {
    if depth > 100 || namespace(e).is_some_and(|ns| ns != FORM) || attr(e, "xml:space").is_some() {
        return None;
    }
    let tag = e.name().raw();
    let parent = match parent {
        FormFieldSchema::REPRESENTABLE => FormFieldSchema::DOCUMENT_CODEC,
        tag => tag,
    };
    // Reserve the bar's ID before descending into columns.
    let generated = if tag == "Table" { generate(e) } else { None };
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
        if control && let Some(updated) = project(child, tag, version, depth + 1, generate) {
            children.get_or_insert_with(|| e.children().to_vec())[i] = XmlNode::Element(updated);
        }
    }
    if tag == "Table" {
        project_bar(e, parent, &mut children);
        if let Some(bar) = generated {
            let nodes = children.get_or_insert_with(|| e.children().to_vec());
            nodes.insert(insertion_index(nodes, "AutoCommandBar"), bar);
        }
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
    use super::{FORM, project_generated_table_bars};
    use crate::source_defaults::form_source_input_equal;

    fn form(version: &str, contents: &str) -> String {
        format!(
            r#"<Form xmlns="{FORM}" version="{version}"><ChildItems>{contents}</ChildItems></Form>"#
        )
    }

    #[test]
    fn generated_bars_require_a_menu_and_a_known_ordinary_script() {
        let project = |source: &str, properties: &str| {
            project_generated_table_bars(source.as_bytes(), || {
                Some(format!(
                    "<MetaDataObject><Configuration><Properties>{properties}</Properties></Configuration></MetaDataObject>"
                ).into_bytes())
            })
        };
        let english = "<ScriptVariant>English</ScriptVariant>";
        let grid = r#"<Table name="Grid" id="2"><ContextMenu name="Menu" id="3"/></Table>"#;
        let field = format!(r#"<GanttChartField name="Chart" id="1">{grid}</GanttChartField>"#);
        let source = form("2.21", &field);
        let second = r#"<CalendarField name="Dates" id="4"><Table name="List" id="5"><ContextMenu name="Next" id="6"/></Table></CalendarField>"#;
        let both = form("2.21", &format!("{field}{second}"));
        let projected = project(&both, english).unwrap();
        let expected = both
            .replace(
                "<ContextMenu",
                "<ShowCommandBar>auto</ShowCommandBar><ContextMenu",
            )
            .replace(
                r#"id="3"/>"#,
                r#"id="3"/><AutoCommandBar name="GridCommandBar" id="7"/>"#,
            )
            .replace(
                r#"id="6"/>"#,
                r#"id="6"/><AutoCommandBar name="ListCommandBar" id="8"/>"#,
            );
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
        assert!(project(&expected, english).is_none());
        assert!(project(&source, "<ScriptVariant>Unknown</ScriptVariant>").is_none());
        assert!(
            project(
                &source,
                &format!("{english}<ObjectBelonging>Own</ObjectBelonging>")
            )
            .is_none()
        );
        for version in ["2.21", "2.22"] {
            for id in ["0", "2"] {
                let plain = form(
                    version,
                    &grid.replace(r#"id="2""#, &format!(r#"id="{id}""#)),
                );
                let output = plain.replace(
                    "</Table>",
                    r#"<AutoCommandBar name="GridCommandBar" id="4"/></Table>"#,
                );
                assert!(crate::equal_ignoring_source_formatting(
                    &project(&plain, english).unwrap(),
                    output.as_bytes()
                ));
            }
        }
        assert!(project(&source.replace(r#"id="3""#, r#"id="0""#), english).is_none());
        for invalid in [
            form("2.20", &field),
            form("2.21", &grid.replace("ContextMenu", "ExtendedTooltip")),
            source.replace("<GanttChartField ", "<GanttChartField xmlns='urn:foreign' "),
            source.replace("</Form>", "<BaseForm/></Form>"),
            source.replace("ContextMenu", "AutoCommandBar"),
        ] {
            assert!(project(&invalid, english).is_none(), "{invalid}");
        }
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
