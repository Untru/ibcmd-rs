//! Source-input equivalence for measured Designer form defaults. Only the
//! expected input is completed; a writer's missing or incorrect value fails.
use crate::source_comparison::documents_equal;
use crate::{
    Attribute, AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter,
};

mod adopted_form_commands;
mod adopted_form_data_paths;
mod adopted_form_row_pictures;
pub use adopted_form_row_pictures::project_inherited_form_row_pictures;
mod form_choice_lists;
pub use form_choice_lists::project_choice_list_readback;
mod structural_forms;
pub use adopted_form_commands::{
    project_excluded_table_button_command_names, project_implicit_button_command_names,
    project_stale_base_form_commands,
};
pub use adopted_form_data_paths::project_inherited_form_dynamic_list_paths;
pub use structural_forms::{project_form_bound_write_events, project_form_structural_readback};

fn elements(e: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    e.children().iter().filter_map(|n| {
        if let XmlNode::Element(e) = n {
            Some(e)
        } else {
            None
        }
    })
}
fn attr<'a>(e: &'a XmlElement, key: &str) -> Option<&'a str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Ordinary(n) if n.raw() == key => Some(a.value()),
        _ => None,
    })
}
fn scalar<'a>(e: &'a XmlElement, name: &str) -> Option<&'a str> {
    let mut found = elements(e).filter(|n| n.name().raw() == name);
    let e = found.next()?;
    if found.next().is_some() || !e.attributes().is_empty() {
        return None;
    }
    match e.children() {
        [XmlNode::Text(t)] => Some(t.value()),
        _ => None,
    }
}
fn counterpart<'a>(e: &XmlElement, actual: Option<&'a XmlElement>) -> Option<&'a XmlElement> {
    elements(actual?).find(|candidate| {
        candidate.name() == e.name()
            && attr(candidate, "id") == attr(e, "id")
            && attr(candidate, "name") == attr(e, "name")
    })
}
fn complete(children: &mut Vec<XmlNode>, actual: Option<&XmlElement>, name: &str, value: &str) {
    if children
        .iter()
        .any(|n| matches!(n,XmlNode::Element(e) if e.name().raw()==name))
    {
        return;
    }
    // Only the position comes from the canonical rendering; its scalar value
    // is never trusted as an input default.
    let following = actual.and_then(|a| {
        let mut fields = elements(a).skip_while(|e| e.name().raw() != name);
        fields.next()?;
        fields.next().map(|e| e.name().raw())
    });
    let at = following
        .and_then(|next| {
            children
                .iter()
                .position(|n| matches!(n,XmlNode::Element(e) if e.name().raw()==next))
        })
        .unwrap_or(children.len());
    children.insert(
        at,
        XmlNode::Element(XmlElement::with_parts(
            QName::new(name).expect("static source property name"),
            vec![],
            vec![XmlNode::text(value)],
        )),
    );
}
fn normalized(
    expected: &XmlElement,
    actual: Option<&XmlElement>,
    edition: &str,
    body: bool,
    descriptor_form: bool,
    parent: &str,
    depth: usize,
) -> XmlElement {
    let mut children = expected
        .children()
        .iter()
        .map(|n| match n {
            XmlNode::Element(e) => XmlNode::Element(normalized(
                e,
                counterpart(e, actual),
                edition,
                body,
                descriptor_form,
                expected.name().raw(),
                depth + 1,
            )),
            _ => n.clone(),
        })
        .collect::<Vec<_>>();
    if body && parent == "ChildItems" && expected.name().raw() == "Button" {
        complete(
            &mut children,
            actual,
            "Type",
            ibcmd_schema::form_source_defaults::DESIGNER_BUTTON_TYPE,
        );
    }
    if body
        && depth == 0
        && let Some(value) = scalar(expected, "CommandBarLocation")
            .and_then(|l| ibcmd_schema::form_source_defaults::derived_show_command_bar(edition, l))
    {
        complete(&mut children, actual, "ShowCommandBar", value);
    }
    if descriptor_form
        && depth == 2
        && parent == "Form"
        && expected.name().raw() == "Properties"
        && ibcmd_schema::external_named::ExternalNamedKind::Form
            .property_available("UseInInterfaceCompatibilityMode", edition)
    {
        complete(
            &mut children,
            actual,
            "UseInInterfaceCompatibilityMode",
            ibcmd_schema::external_named::FORM_INTERFACE_COMPATIBILITY_DEFAULT,
        );
    }
    expected.with_children(children)
}
fn namespace(e: &XmlElement) -> Option<&str> {
    e.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Namespace(None) => Some(a.value()),
        _ => None,
    })
}

/// The XML spellings accepted by the measured sparse-empty managed-form
/// writer. No other properties, attributes or child nodes are inferred.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SparseFormEdition {
    V2_20,
    V2_21,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SparseEmptyForm {
    pub edition: SparseFormEdition,
    /// Native export writes an unnamed default bar followed by `<Attributes/>`.
    pub canonical_export: bool,
}

/// A fully shape-checked native sparse form. The entire document must be
/// free of any form data; unused namespace declarations do not describe a
/// property. Explicit root properties, children, or unknown attributes stay
/// in the normal writer and strict verification paths.
pub fn sparse_empty_form(source: &[u8]) -> Option<SparseEmptyForm> {
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some("http://v8.1c.ru/8.3/xcf/logform")
        || root
            .attributes()
            .iter()
            .any(|a| matches!(a.kind(), AttributeKind::Ordinary(n) if n.raw() != "version"))
    {
        return None;
    }
    let edition = match attr(root, "version")? {
        "2.20" => SparseFormEdition::V2_20,
        "2.21" => SparseFormEdition::V2_21,
        _ => return None,
    };
    let whitespace =
        |node: &XmlNode| matches!(node, XmlNode::Text(t) if t.value().trim().is_empty());
    let mut attributes = false;
    let mut command_bar = false;
    for node in root.children() {
        if whitespace(node) {
            continue;
        }
        let XmlNode::Element(e) = node else {
            return None;
        };
        if !attributes
            && !command_bar
            && e.name().raw() == "AutoCommandBar"
            && e.attributes().len() == 2
            && attr(e, "name") == Some("")
            && attr(e, "id") == Some("-1")
            && e.children().iter().all(whitespace)
        {
            command_bar = true;
        } else if !attributes
            && e.name().raw() == "Attributes"
            && e.attributes().is_empty()
            && e.children().iter().all(whitespace)
        {
            attributes = true;
        } else {
            return None;
        }
    }
    if command_bar && !attributes {
        return None;
    }
    Some(SparseEmptyForm {
        edition,
        canonical_export: command_bar && attributes,
    })
}

/// Require the native canonical sparse export, not arbitrary omitted fields.
pub fn sparse_empty_form_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    let (Some(expected), Some(actual)) = (sparse_empty_form(expected), sparse_empty_form(actual))
    else {
        return false;
    };
    actual.canonical_export && expected.edition == actual.edition
}

/// Complete the two independently measured compact root descriptors. An
/// explicit property, even an invalid or empty value, is never rewritten.
/// This only accepts the observed complete compact inventories; it does not
/// infer defaults for partially specified, adopted or differently namespaced
/// descriptors. The lossless writer preserves all original source lexemes.
pub fn normalize_compact_metadata(source: &[u8]) -> Option<Vec<u8>> {
    use ibcmd_schema::metadata_source_defaults as defaults;
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    if root.name().raw() != "MetaDataObject"
        || namespace(root) != Some("http://v8.1c.ru/8.3/MDClasses")
        || !matches!(attr(root, "version"), Some("2.20" | "2.21"))
    {
        return None;
    }
    let mut roots = elements(root);
    let object = roots.next()?;
    if roots.next().is_some() || namespace(object).is_some() {
        return None;
    }
    let kind = object.name().raw();
    let (compact, omitted) = match kind {
        "CommonModule" => (
            defaults::COMMON_MODULE_COMPACT_PROPERTIES,
            defaults::COMMON_MODULE_DEFAULTS,
        ),
        "Document" => (
            defaults::DOCUMENT_COMPACT_PROPERTIES,
            defaults::DOCUMENT_DEFAULTS,
        ),
        _ => return None,
    };
    // The observed shapes are main-configuration roots, not extension
    // adoption descriptors. A compact Document has empty ChildObjects.
    let object_fields = elements(object).map(|e| e.name().raw()).collect::<Vec<_>>();
    if elements(object).any(|e| namespace(e).is_some()) {
        return None;
    }
    if (kind == "CommonModule" && object_fields != ["Properties"])
        || (kind == "Document" && object_fields != ["InternalInfo", "Properties", "ChildObjects"])
    {
        return None;
    }
    if kind == "Document" {
        let children = elements(object).find(|e| e.name().raw() == "ChildObjects")?;
        if !children.attributes().is_empty() || elements(children).next().is_some() {
            return None;
        }
    }
    let properties = elements(object).find(|e| e.name().raw() == "Properties")?;
    if !properties.attributes().is_empty() || elements(properties).any(|e| namespace(e).is_some()) {
        return None;
    }
    let names = elements(properties)
        .map(|e| e.name().raw())
        .collect::<Vec<_>>();
    if names.len() != compact.len() || !compact.iter().all(|name| names.contains(name)) {
        return None;
    }
    if kind == "CommonModule" && scalar(properties, "Server") != Some("true") {
        return None;
    }
    let name = scalar(properties, "Name").filter(|s| !s.is_empty())?;
    let mut completed = properties.children().to_vec();
    for &(property, value) in omitted {
        let children = if value.is_empty() {
            vec![]
        } else {
            vec![XmlNode::text(value)]
        };
        completed.push(XmlNode::Element(XmlElement::with_parts(
            QName::new(property).expect("schema property name"),
            vec![],
            children,
        )));
    }
    if kind == "Document" {
        // The native default input field refers to this very document; its
        // name is never taken from the candidate's rendered result.
        if !root.attributes().iter().any(|a| {
            matches!(a.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "xr")
                && a.value() == "http://v8.1c.ru/8.3/xcf/readable"
        }) {
            return None;
        }
        let field = XmlElement::with_parts(
            QName::new("xr:Field").expect("schema field name"),
            vec![],
            vec![XmlNode::text(format!(
                "Document.{name}.{}",
                defaults::DOCUMENT_DEFAULT_INPUT_FIELD
            ))],
        );
        completed.push(XmlNode::Element(XmlElement::with_parts(
            QName::new("InputByString").expect("schema property name"),
            vec![],
            vec![XmlNode::Element(field)],
        )));
    }
    let replace = |parent: &XmlElement, child: &XmlElement, expanded: XmlElement| {
        parent.with_children(
            parent
                .children()
                .iter()
                .map(|node| match node {
                    XmlNode::Element(e) if std::ptr::eq(e, child) => {
                        XmlNode::Element(expanded.clone())
                    }
                    _ => node.clone(),
                })
                .collect(),
        )
    };
    let expanded = replace(object, properties, properties.with_children(completed));
    let expanded = replace(root, object, expanded);
    XmlWriter::to_vec_with_policy(
        &document.with_root(expanded),
        LexicalPolicy::Preserve,
        ibcmd_core::source_policy::SourceOperationPolicy::Source,
    )
    .ok()
}
fn compare(expected: &[u8], actual: &[u8], body: bool) -> bool {
    let (Ok(expected), Ok(actual)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let root = expected.root();
    let edition = attr(root, "version").unwrap_or("");
    let valid = if body {
        root.name().raw() == "Form" && namespace(root) == Some("http://v8.1c.ru/8.3/xcf/logform")
    } else {
        root.name().raw() == "MetaDataObject"
            && namespace(root) == Some("http://v8.1c.ru/8.3/MDClasses")
    };
    if !valid || !matches!(edition, "2.20" | "2.21") {
        return false;
    }
    let descriptor_form = !body
        && elements(root).count() == 1
        && elements(root)
            .next()
            .is_some_and(|e| e.name().raw() == "Form");
    let completed = normalized(
        root,
        Some(actual.root()),
        edition,
        body,
        descriptor_form,
        "",
        0,
    );
    documents_equal(&expected.with_root(completed), &actual)
}
/// Full form-body input equivalence after completing only measured omitted
/// Designer values. Explicit non-defaults and every unknown property remain.
pub fn form_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, true)
}
/// Metadata descriptor equivalence; the 2.21 Form compatibility mode is the
/// only completed property. Opaque XML resources never use this comparison.
pub fn metadata_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    compare(expected, actual, false)
}

/// Compare a form after completing the measured anonymous table and label
/// column services. The native exporter numbers them after existing items.
/// An explicit service, a nonempty service, or any other source change must
/// still match the original source exactly.
pub fn implicit_form_control_services_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    project_implicit_form_control_services(expected)
        .is_some_and(|projected| crate::equal_ignoring_source_formatting(&projected, actual))
}

pub fn project_implicit_form_control_services(expected: &[u8]) -> Option<Vec<u8>> {
    fn max_item_id(node: &XmlElement) -> Option<u64> {
        if matches!(
            node.name().raw(),
            "Attributes" | "Commands" | "Parameters" | "CommandInterface"
        ) {
            return Some(0);
        }
        if node.name().raw() == "BaseForm" || attr(node, "xml:space").is_some() {
            return None;
        }
        let own = if attr(node, "name").is_some() {
            match attr(node, "id") {
                Some("-1") | None => 0,
                Some(id) => id.parse::<u64>().ok().filter(|id| *id > 0)?,
            }
        } else {
            0
        };
        elements(node).try_fold(own, |max, child| Some(max.max(max_item_id(child)?)))
    }

    fn service(kind: &str, name: &str, next_id: &mut u64, body: Vec<XmlNode>) -> Option<XmlNode> {
        *next_id = next_id.checked_add(1)?;
        identified_service(kind, name, *next_id, body)
    }

    fn identified_service(kind: &str, name: &str, id: u64, body: Vec<XmlNode>) -> Option<XmlNode> {
        Some(XmlNode::Element(XmlElement::with_parts(
            QName::new(kind).ok()?,
            vec![
                Attribute::ordinary(QName::new("name").ok()?, name),
                Attribute::ordinary(QName::new("id").ok()?, id.to_string()),
            ],
            body,
        )))
    }

    fn plain_element(kind: &str, children: Vec<XmlNode>) -> Option<XmlNode> {
        Some(XmlNode::Element(XmlElement::with_parts(
            QName::new(kind).ok()?,
            Vec::new(),
            children,
        )))
    }

    fn implicit_table_services(
        node: &XmlElement,
        dynamic_lists: &std::collections::BTreeSet<&str>,
        next_id: &mut u64,
    ) -> Option<Vec<XmlNode>> {
        use ibcmd_schema::form_source_defaults::IMPLICIT_TABLE_ADDITIONS;
        if node.name().raw() != "Table"
            || !scalar(node, "DataPath").is_some_and(|path| dynamic_lists.contains(path))
            || !elements(node).any(|child| child.name().raw() == "ContextMenu")
            || !elements(node).any(|child| child.name().raw() == "AutoCommandBar")
            || elements(node).any(|child| {
                child.name().raw() == "ExtendedTooltip"
                    || IMPLICIT_TABLE_ADDITIONS
                        .iter()
                        .any(|(tag, _, _)| child.name().raw() == *tag)
            })
        {
            return Some(Vec::new());
        }
        let table = attr(node, "name").filter(|name| !name.is_empty())?;
        attr(node, "id")
            .and_then(|id| id.parse::<u64>().ok())
            .filter(|id| *id > 0)?;
        let mut services = vec![service(
            "ExtendedTooltip",
            &format!("{table}ExtendedTooltip"),
            next_id,
            Vec::new(),
        )?];
        for (tag, suffix, source_type) in IMPLICIT_TABLE_ADDITIONS {
            let name = format!("{table}{suffix}");
            *next_id = next_id.checked_add(1)?;
            let addition_id = *next_id;
            let source = plain_element(
                "AdditionSource",
                vec![
                    plain_element("Item", vec![XmlNode::text(table)])?,
                    plain_element("Type", vec![XmlNode::text(source_type)])?,
                ],
            )?;
            let menu = service(
                "ContextMenu",
                &format!("{name}ContextMenu"),
                next_id,
                Vec::new(),
            )?;
            let tip = service(
                "ExtendedTooltip",
                &format!("{name}ExtendedTooltip"),
                next_id,
                Vec::new(),
            )?;
            services.push(identified_service(
                tag,
                &name,
                addition_id,
                vec![source, menu, tip],
            )?);
        }
        Some(services)
    }

    fn complete_services(
        node: &XmlElement,
        parent: &str,
        grandparent: &str,
        dynamic_lists: &std::collections::BTreeSet<&str>,
        next_id: &mut u64,
    ) -> Option<XmlElement> {
        if matches!(
            node.name().raw(),
            "Attributes" | "Commands" | "Parameters" | "CommandInterface"
        ) {
            return Some(node.clone());
        }
        // Table services are numbered before its own column services, even
        // though the table's packed column slots precede some service slots.
        let table_services = implicit_table_services(node, dynamic_lists, next_id)?;
        let mut children = node
            .children()
            .iter()
            .map(|child| {
                if let XmlNode::Element(element) = child {
                    complete_services(element, node.name().raw(), parent, dynamic_lists, next_id)
                        .map(XmlNode::Element)
                } else {
                    Some(child.clone())
                }
            })
            .collect::<Option<Vec<_>>>()?;
        let service_position = children.iter().position(|child| {
            matches!(child, XmlNode::Element(element) if element.name().raw() == "ChildItems")
        }).unwrap_or(children.len());
        children.splice(service_position..service_position, table_services);
        if parent == "ChildItems"
            && ibcmd_schema::form_source_defaults::is_implicit_label_column(
                grandparent,
                node.name().raw(),
            )
            && !elements(node)
                .any(|child| matches!(child.name().raw(), "ContextMenu" | "ExtendedTooltip"))
        {
            let name = attr(node, "name").filter(|name| !name.is_empty())?;
            attr(node, "id")?;
            for kind in ["ContextMenu", "ExtendedTooltip"] {
                children.push(service(
                    kind,
                    &format!("{name}{kind}"),
                    next_id,
                    Vec::new(),
                )?);
            }
        }
        Some(node.with_children(children))
    }

    let expected = XmlReader::from_slice(expected).ok()?;
    let root = expected.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some("http://v8.1c.ru/8.3/xcf/logform")
        || attr(root, "version") != Some("2.20")
    {
        return None;
    }
    let initial_id = max_item_id(root)?;
    let dynamic_lists = elements(root)
        .filter(|node| node.name().raw() == "Attributes")
        .flat_map(elements)
        .filter(|attribute| {
            attribute.name().raw() == "Attribute"
                && elements(attribute).any(|node| {
                    node.name().raw() == "Type"
                        && scalar(node, "v8:Type") == Some("cfg:DynamicList")
                })
        })
        .filter_map(|attribute| attr(attribute, "name"))
        .collect();
    let mut next_id = initial_id;
    let completed = complete_services(root, "", "", &dynamic_lists, &mut next_id)?;
    if next_id == initial_id {
        return None;
    }
    crate::XmlWriter::to_vec(
        &expected.with_root(completed),
        crate::LexicalPolicy::Preserve,
    )
    .ok()
}
/// EDT can omit a picture placeholder's zero index and repeat an identical
/// full-column merge. The native exporter collapses duplicate regions.
pub fn spreadsheet_source_input_equal(expected: &[u8], actual: &[u8]) -> bool {
    fn full_column_merge_key(node: &XmlElement) -> Option<(&str, &str, Option<&str>)> {
        if node.name().raw() != "merge"
            || !node.attributes().is_empty()
            || scalar(node, "r") != Some("-1")
        {
            return None;
        }
        let column = scalar(node, "c")?;
        let width = scalar(node, "w")?;
        if column.parse::<u32>().is_err() || width.parse::<u32>().ok()? == 0 {
            return None;
        }
        let height = scalar(node, "h");
        let names = if let Some(height) = height {
            height.parse::<u32>().ok()?;
            &["r", "c", "h", "w"][..]
        } else {
            &["r", "c", "w"][..]
        };
        if node.children().iter().any(|child| {
            !matches!(child, XmlNode::Text(text) if text.value().trim().is_empty())
                && !matches!(child, XmlNode::Element(_))
        }) || !elements(node)
            .map(|child| child.name().raw())
            .eq(names.iter().copied())
        {
            return None;
        }
        Some((column, width, height))
    }

    fn collapse_column_merges(root: XmlElement) -> XmlElement {
        let mut seen = std::collections::BTreeSet::new();
        let children = root
            .children()
            .iter()
            .filter(|child| {
                let XmlNode::Element(node) = child else {
                    return true;
                };
                full_column_merge_key(node).is_none_or(|key| seen.insert(key))
            })
            .cloned()
            .collect();
        root.with_children(children)
    }

    fn without_zero_picture_indexes(root: &XmlElement) -> Option<XmlElement> {
        if root.name().raw() != "document"
            || namespace(root) != Some("http://v8.1c.ru/8.2/data/spreadsheet")
            || attr(root, "xml:space").is_some()
        {
            return None;
        }
        let children = root.children().iter().map(|child| {
            if let XmlNode::Element(drawing) = child
                && drawing.name().raw() == "drawing"
                && drawing.attributes().is_empty()
                && scalar(drawing, "drawingType") == Some("Picture")
                && scalar(drawing, "pictureIndex") == Some("0")
            {
                return XmlNode::Element(drawing.with_children(drawing.children().iter()
                    .filter(|node| !matches!(node, XmlNode::Element(index) if index.name().raw() == "pictureIndex"))
                    .cloned()
                    .collect()));
            }
            child.clone()
        }).collect();
        Some(root.with_children(children))
    }

    let (Ok(expected), Ok(actual)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let (Some(a), Some(b)) = (
        without_zero_picture_indexes(expected.root()),
        without_zero_picture_indexes(actual.root()),
    ) else {
        return false;
    };
    documents_equal(
        &expected.with_root(collapse_column_merges(a)),
        &actual.with_root(b),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn omitted_table_services_require_the_whole_empty_quartet_and_exact_source() {
        let wrap = |services: &str, field_services: &str| {
            format!(
                "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:v8='http://v8.1c.ru/8.1/data/core' version='2.20'><ChildItems><Table name='Rows' id='1'><DataPath>Rows</DataPath><ContextMenu name='RowsMenu' id='2'/><AutoCommandBar name='RowsBar' id='3'/>{services}<ChildItems><LabelField name='Probe' id='4'>{field_services}</LabelField></ChildItems></Table></ChildItems><Attributes><Attribute name='Rows' id='1'><Type><v8:Type>cfg:DynamicList</v8:Type></Type></Attribute></Attributes></Form>"
            )
        };
        let tooltip = "<ExtendedTooltip name='RowsExtendedTooltip' id='5'/>";
        let services = concat!(
            "<ExtendedTooltip name='RowsExtendedTooltip' id='5'/>",
            "<SearchStringAddition name='RowsSearchString' id='6'><AdditionSource><Item>Rows</Item><Type>SearchStringRepresentation</Type></AdditionSource><ContextMenu name='RowsSearchStringContextMenu' id='7'/><ExtendedTooltip name='RowsSearchStringExtendedTooltip' id='8'/></SearchStringAddition>",
            "<ViewStatusAddition name='RowsViewStatus' id='9'><AdditionSource><Item>Rows</Item><Type>ViewStatusRepresentation</Type></AdditionSource><ContextMenu name='RowsViewStatusContextMenu' id='10'/><ExtendedTooltip name='RowsViewStatusExtendedTooltip' id='11'/></ViewStatusAddition>",
            "<SearchControlAddition name='RowsSearchControl' id='12'><AdditionSource><Item>Rows</Item><Type>SearchControl</Type></AdditionSource><ContextMenu name='RowsSearchControlContextMenu' id='13'/><ExtendedTooltip name='RowsSearchControlExtendedTooltip' id='14'/></SearchControlAddition>",
        );
        let field_services = "<ContextMenu name='ProbeContextMenu' id='15'/><ExtendedTooltip name='ProbeExtendedTooltip' id='16'/>";
        let source = wrap("", "");
        let actual = wrap(services, field_services);
        let eq = super::implicit_form_control_services_input_equal;
        assert!(eq(source.as_bytes(), actual.as_bytes()));
        assert!(!eq(wrap(tooltip, "").as_bytes(), actual.as_bytes()));
        assert!(!eq(
            source.as_bytes(),
            wrap(tooltip, field_services).as_bytes()
        ));
        for changed in [
            actual.replace("<Item>Rows</Item>", "<Item>OtherRows</Item>"),
            actual.replace(
                "<Type>ViewStatusRepresentation</Type>",
                "<Type>SearchControl</Type>",
            ),
            actual.replace(
                "id='5'/>",
                "id='5'><Title>Authored</Title></ExtendedTooltip>",
            ),
            actual.replace("id='11'/>", "id='30'/>"),
        ] {
            assert!(!eq(source.as_bytes(), changed.as_bytes()));
        }
    }

    #[test]
    fn anonymous_label_column_services_are_the_only_accepted_completion() {
        let wrap = |table: &str, services: &str| {
            format!(
                "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.20'><ChildItems><{table} id='1' name='List'><ChildItems><LabelField id='2' name='Probe'>{services}</LabelField></ChildItems></{table}></ChildItems></Form>"
            )
        };
        let controls = "<ContextMenu name='ProbeContextMenu' id='3'/><ExtendedTooltip name='ProbeExtendedTooltip' id='4'/>";
        let source = wrap("Table", "");
        let actual = wrap("Table", controls);
        let eq = super::implicit_form_control_services_input_equal;
        assert!(eq(source.as_bytes(), actual.as_bytes()));
        assert!(!eq(
            wrap("UsualGroup", "").as_bytes(),
            wrap("UsualGroup", controls).as_bytes()
        ));
        assert!(!eq(
            wrap("Table", "<ContextMenu name='ProbeContextMenu' id='3'/>").as_bytes(),
            actual.as_bytes()
        ));
        for changed in [
            actual.replace("id='4'", "id='5'"),
            actual.replace("ProbeContextMenu", "OtherMenu"),
            actual.replace(
                "id='3'/>",
                "id='3'><Autofill>false</Autofill></ContextMenu>",
            ),
            actual.replace(
                "id='4'/>",
                "id='4'><Title>Authored</Title></ExtendedTooltip>",
            ),
        ] {
            assert!(!eq(source.as_bytes(), changed.as_bytes()));
        }
    }

    #[test]
    fn spreadsheet_collapses_only_exact_full_column_merges() {
        use super::spreadsheet_source_input_equal as equivalent;
        let wrap = |regions: &str| {
            format!("<document xmlns='http://v8.1c.ru/8.2/data/spreadsheet'>{regions}</document>")
        };
        let one = "<merge><r>-1</r><c>13</c><w>7</w></merge>";
        let other = "<merge><r>-1</r><c>13</c><w>8</w></merge>";
        let with_duplicates = wrap(&format!("{one}{other}{one}"));
        let unique = wrap(&format!("{one}{other}"));
        let measured = "<merge><r>-1</r><c>24</c><h>2</h><w>11</w></merge>";
        assert!(equivalent(
            wrap(&format!("{measured}{measured}")).as_bytes(),
            wrap(measured).as_bytes()
        ));
        assert!(equivalent(with_duplicates.as_bytes(), unique.as_bytes()));
        assert!(!equivalent(unique.as_bytes(), with_duplicates.as_bytes()));
        assert!(!equivalent(
            with_duplicates.as_bytes(),
            wrap(one).as_bytes()
        ));
        for distinct in [
            one.replace("<r>-1</r>", "<r>0</r>"),
            one.replace("<w>7</w>", "<h>1</h><w>7</w>"),
            one.replace("<merge>", "<merge xmlns='other'>"),
            one.replace("<w>7</w>", "<w>7</w><!-- content -->"),
        ] {
            assert!(!equivalent(
                wrap(&format!("{one}{distinct}")).as_bytes(),
                wrap(one).as_bytes()
            ));
        }
    }

    #[test]
    fn spreadsheet_omits_only_the_zero_default_for_picture_placeholders() {
        let xml = |kind, indexes: &str| {
            format!(
                "<document xmlns='http://v8.1c.ru/8.2/data/spreadsheet'><drawing><drawingType>{kind}</drawingType><id>1</id>{indexes}</drawing></document>"
            )
        };
        let empty = xml("Picture", "");
        let equivalent = super::spreadsheet_source_input_equal;
        assert!(equivalent(
            empty.as_bytes(),
            xml("Picture", "<pictureIndex>0</pictureIndex>").as_bytes()
        ));
        for indexes in [
            "<pictureIndex>1</pictureIndex>",
            "<pictureIndex/>",
            "<pictureIndex>0</pictureIndex><pictureIndex>0</pictureIndex>",
        ] {
            assert!(!equivalent(
                empty.as_bytes(),
                xml("Picture", indexes).as_bytes()
            ));
        }
        assert!(!equivalent(
            xml("Chart", "").as_bytes(),
            xml("Chart", "<pictureIndex>0</pictureIndex>").as_bytes()
        ));
    }
    use super::*;

    #[test]
    fn sparse_form_comparison_requires_complete_empty_shape_and_canonical_export() {
        let compact = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"/>"#;
        let canonical = "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:v8='http://v8.1c.ru/8.1/data/core' version='2.20'><AutoCommandBar name='' id='-1'/><Attributes/></Form>";
        assert!(sparse_empty_form_input_equal(compact, canonical.as_bytes()));
        assert!(!sparse_empty_form_input_equal(compact, compact));
        for changed in [
            canonical.replace("2.20", "2.21"),
            canonical.replace("<AutoCommandBar name='' id='-1'/>", ""),
            canonical.replace("name=''", "name='FormCommandBar'"),
            canonical.replace("id='-1'", "id='1'"),
            canonical.replace(
                "<AutoCommandBar name='' id='-1'/>",
                "<AutoCommandBar name='' id='-1'><ChildItems/></AutoCommandBar>",
            ),
            canonical.replace(
                "<AutoCommandBar name='' id='-1'/>",
                "<AutoCommandBar name='' id='-1' xmlns='urn:foreign'/>",
            ),
            canonical.replace(
                "<Attributes/>",
                "<Attributes><Attribute name='Value' id='1'/></Attributes>",
            ),
            canonical.replace("<Attributes/>", "<Attributes/><Enabled>false</Enabled>"),
            canonical.replace("<Attributes/>", "<Attributes/><Attributes/>"),
            canonical.replace("<Attributes/>", "<Attributes xmlns='urn:foreign'/>"),
            canonical.replace("version='2.20'", "version='2.20' unknown='true'"),
        ] {
            assert!(
                !sparse_empty_form_input_equal(compact, changed.as_bytes()),
                "{changed}"
            );
        }
    }

    #[test]
    fn compact_metadata_adds_only_known_omissions_and_keeps_original_lexemes() {
        let compact = concat!(
            "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.20'>",
            "<CommonModule uuid='33333333-3333-3333-3333-333333333333'>",
            "<Properties><Name>M</Name><Synonym/><Comment>one\r\ntwo&#13;three</Comment>",
            "<Server>true</Server></Properties></CommonModule></MetaDataObject>"
        );
        let completed =
            String::from_utf8(normalize_compact_metadata(compact.as_bytes()).unwrap()).unwrap();
        assert!(completed.contains("<Comment>one\r\ntwo&#13;three</Comment>"));
        assert!(completed.contains("<ClientOrdinaryApplication>true</ClientOrdinaryApplication>"));
        assert!(completed.contains("<ReturnValuesReuse>DontUse</ReturnValuesReuse>"));
        for changed in [
            compact.replace("<Server>true</Server>", "<Server>maybe</Server>"),
            compact.replace(
                "<Server>true</Server>",
                "<Server>true</Server><ReturnValuesReuse/>",
            ),
            compact.replace(
                "<Server>true</Server>",
                "<Server>true</Server><Unknown>false</Unknown>",
            ),
            compact.replace("<Name>M</Name>", "<Name>M</Name><Name>D</Name>"),
            compact.replace("<Comment>", "<Comment xmlns='urn:foreign'>"),
        ] {
            assert!(normalize_compact_metadata(changed.as_bytes()).is_none());
        }
    }
    #[test]
    fn known_source_omissions_require_the_exact_rendered_values() {
        let wrap = |body: &str| {
            format!("<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.21'>{body}</Form>")
        };
        let source = wrap(
            "<CommandBarLocation>None</CommandBarLocation><ChildItems><Button name='B' id='1'><CommandName>C</CommandName></Button></ChildItems>",
        );
        let rendered = wrap(
            "<CommandBarLocation>None</CommandBarLocation><ShowCommandBar>false</ShowCommandBar><ChildItems><Button name='B' id='1'><Type>UsualButton</Type><CommandName>C</CommandName></Button></ChildItems>",
        );
        assert!(form_source_input_equal(
            source.as_bytes(),
            rendered.as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered
                .replace("UsualButton", "CommandBarButton")
                .as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered.replace(">false<", ">true<").as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            source.as_bytes()
        ));
        assert!(!form_source_input_equal(
            source.as_bytes(),
            rendered
                .replace(
                    "<CommandName>C</CommandName>",
                    "<CommandName>C</CommandName><Unknown>1</Unknown>"
                )
                .as_bytes()
        ));
        let source = "<MetaDataObject xmlns='http://v8.1c.ru/8.3/MDClasses' version='2.21'><Form><Properties><Name>F</Name></Properties></Form></MetaDataObject>";
        let rendered = source.replace(
            "</Properties>",
            "<UseInInterfaceCompatibilityMode>Any</UseInInterfaceCompatibilityMode></Properties>",
        );
        assert!(metadata_source_input_equal(
            source.as_bytes(),
            rendered.as_bytes()
        ));
        assert!(!metadata_source_input_equal(
            source.as_bytes(),
            rendered.replace(">Any<", ">Other<").as_bytes()
        ));
    }
}
