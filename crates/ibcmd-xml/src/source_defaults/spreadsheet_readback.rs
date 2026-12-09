//! The binary spreadsheet stores format and font indices in first-use order.
//! Compare their definitions and remap the references before comparing the
//! source trees. Named areas may also be serialized in name order.
use super::{elements, scalar};
use crate::source_comparison::{documents_equal, source_elements_equal};
use crate::{AttributeKind, QName, XmlDocument, XmlElement, XmlNode, XmlText};

const BORDERS: [&str; 4] = ["leftBorder", "topBorder", "rightBorder", "bottomBorder"];

pub(super) fn equivalent(expected: &XmlDocument, actual: &XmlDocument) -> bool {
    let expected_root = expected.root();
    let actual_root = actual.root();
    let expected_fonts = pool(expected_root, "font");
    let actual_fonts = pool(actual_root, "font");
    let Some(font_indices) = pool_indices(&expected_fonts, &actual_fonts) else {
        return false;
    };

    let expected_formats = pool(expected_root, "format");
    let actual_formats = pool(actual_root, "format");
    let Some(mapped_expected) = expected_formats
        .iter()
        .map(|format| normalize_format(format, Some(&font_indices)))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let Some(mapped_actual) = actual_formats
        .iter()
        .map(|format| normalize_format(format, None))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let Some(format_indices) = pool_indices(
        &mapped_expected.iter().collect::<Vec<_>>(),
        &mapped_actual.iter().collect::<Vec<_>>(),
    ) else {
        return false;
    };
    let core_namespace = expected_root.attributes().iter().any(|attribute| {
        matches!(attribute.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "v8")
            && attribute.value() == "http://v8.1c.ru/8.1/data/core"
    });
    let Some(expected_root) = normalize_tree(
        expected_root,
        &mut Vec::new(),
        &expected_formats,
        Some(&format_indices),
        core_namespace,
    ) else {
        return false;
    };
    let Some(actual_root) =
        normalize_tree(actual_root, &mut Vec::new(), &actual_formats, None, false)
    else {
        return false;
    };
    let expected_root = replace_pool(&expected_root, "font", actual_fonts.into_iter().cloned());
    let expected_root = replace_pool(&expected_root, "format", mapped_actual.iter().cloned());
    let actual_root = replace_pool(&actual_root, "format", mapped_actual.into_iter());
    let expected_named = pool(&expected_root, "namedItem");
    let actual_named = pool(&actual_root, "namedItem");
    let Some(named_order) = pool_indices(&actual_named, &expected_named) else {
        return false;
    };
    let expected_root = replace_pool(
        &expected_root,
        "namedItem",
        named_order
            .into_iter()
            .map(|index| expected_named[index].clone()),
    );
    documents_equal(
        &expected.with_root(expected_root),
        &actual.with_root(actual_root),
    )
}

fn pool<'a>(root: &'a XmlElement, name: &str) -> Vec<&'a XmlElement> {
    elements(root)
        .filter(|element| element.name().raw() == name)
        .collect()
}

fn pool_indices(expected: &[&XmlElement], actual: &[&XmlElement]) -> Option<Vec<usize>> {
    if expected.len() != actual.len() {
        return None;
    }
    let mut used = vec![false; actual.len()];
    expected
        .iter()
        .map(|entry| {
            let index = actual.iter().enumerate().position(|(index, candidate)| {
                !used[index] && source_elements_equal(entry, candidate)
            })?;
            used[index] = true;
            Some(index)
        })
        .collect()
}

fn replace_pool(
    root: &XmlElement,
    name: &str,
    mut replacements: impl Iterator<Item = XmlElement>,
) -> XmlElement {
    root.with_children(
        root.children()
            .iter()
            .map(|child| match child {
                XmlNode::Element(element) if element.name().raw() == name => {
                    XmlNode::Element(replacements.next().expect("matched pool sizes"))
                }
                _ => child.clone(),
            })
            .collect(),
    )
}

fn normalize_format(format: &XmlElement, font_indices: Option<&[usize]>) -> Option<XmlElement> {
    if !format.attributes().is_empty() {
        return None;
    }
    let border = scalar(format, "border").filter(|line| {
        line.parse::<usize>().is_ok()
            && elements(format).all(|child| {
                !BORDERS.contains(&child.name().raw()) && !child.name().raw().starts_with("drawing")
            })
    });
    let mut children = Vec::new();
    for child in format.children() {
        match child {
            XmlNode::Element(element) if element.name().raw() == "border" => {
                if let Some(line) = border {
                    children.extend(BORDERS.map(|name| scalar_node(name, line)));
                } else {
                    children.push(child.clone());
                }
            }
            XmlNode::Element(element) if element.name().raw() == "font" => {
                let index = scalar(format, "font")?.parse::<usize>().ok()?;
                children.push(match font_indices {
                    Some(indices) => scalar_node("font", &indices.get(index)?.to_string()),
                    None => child.clone(),
                });
            }
            _ => children.push(child.clone()),
        }
    }
    Some(format.with_children(children))
}

fn scalar_node(name: &str, value: &str) -> XmlNode {
    XmlNode::Element(XmlElement::with_parts(
        QName::new(name).expect("spreadsheet element name"),
        Vec::new(),
        vec![XmlNode::Text(XmlText::new(value))],
    ))
}

fn normalize_tree<'a>(
    node: &'a XmlElement,
    path: &mut Vec<&'a str>,
    formats: &[&XmlElement],
    format_indices: Option<&[usize]>,
    remove_editor_preview: bool,
) -> Option<XmlElement> {
    let path_here = path.as_slice();
    let compact_cell_columns = path_here == ["rowsItem", "row"];
    let remove_preview = path_here == ["rowsItem", "row", "c", "c"]
        && remove_editor_preview
        && scalar(node, "parameter").is_some()
        && !elements(node).any(|child| child.name().raw() == "tfl")
        && scalar(node, "f")
            .and_then(|value| value.parse::<usize>().ok()?.checked_sub(1))
            .and_then(|index| scalar(formats.get(index)?, "fillType"))
            == Some("Parameter");
    let omit_zero_width = path_here == ["merge"]
        && scalar(node, "h")
            .and_then(|height| height.parse::<usize>().ok())
            .is_some_and(|height| height > 0)
        && scalar(node, "r")
            .and_then(|row| row.parse::<usize>().ok())
            .is_some()
        && scalar(node, "c")
            .and_then(|column| column.parse::<usize>().ok())
            .is_some()
        && scalar(node, "w") == Some("0");
    let format_reference = match path_here {
        [] => Some("defaultFormatIndex"),
        ["rowsItem", "row", "c", "c"]
        | [
            "leftHeader" | "leftFooter" | "centerHeader" | "centerFooter" | "rightHeader"
            | "rightFooter",
        ] => Some("f"),
        ["rowsItem", "row"]
        | ["rowsItem", "row", "c", "c", "note"]
        | ["columns"]
        | ["columns", "columnsItem", "column"]
        | ["drawing"] => Some("formatIndex"),
        ["rowsItem"] | ["rowsItem", "row", "c"] | ["columns", "columnsItem"] | ["merge"] => None,
        _ => return Some(node.clone()),
    };
    if !path_here.is_empty() && !node.attributes().is_empty() {
        return None;
    }
    let mut next_column = 0usize;
    let mut children = Vec::new();
    for child in node.children() {
        let XmlNode::Element(element) = child else {
            children.push(child.clone());
            continue;
        };
        let name = element.name().raw();
        if (remove_preview
            && name == "tl"
            && is_preview(element)
            && elements(node)
                .filter(|child| child.name().raw() == "tl")
                .count()
                == 1)
            || (omit_zero_width && name == "w")
        {
            continue;
        }
        if Some(name) == format_reference
            && let Some(indices) = format_indices
        {
            let original = scalar(node, name)?.parse::<usize>().ok()?;
            let mapped = match original.checked_sub(1) {
                Some(index) => indices.get(index)? + 1,
                None => 0,
            };
            children.push(scalar_node(name, &mapped.to_string()));
            continue;
        }
        path.push(name);
        let mut normalized = normalize_tree(
            element,
            path,
            formats,
            format_indices,
            remove_editor_preview,
        )?;
        path.pop();
        if compact_cell_columns && name == "c" && element.attributes().is_empty() {
            let column = match scalar(element, "i") {
                Some(value) => value.parse::<usize>().ok()?,
                None if elements(element).any(|child| child.name().raw() == "i") => return None,
                None => next_column,
            };
            if column == next_column {
                normalized = normalized.with_children(normalized.children().iter()
                    .filter(|node| !matches!(node, XmlNode::Element(child) if child.name().raw() == "i"))
                    .cloned().collect());
            }
            next_column = column.checked_add(1)?;
        }
        children.push(XmlNode::Element(normalized));
    }
    Some(node.with_children(children))
}

fn is_preview(text: &XmlElement) -> bool {
    let structural = |node: &XmlElement| {
        node.attributes().is_empty()
            && node.children().iter().all(|part| match part {
                XmlNode::Element(_) => true,
                XmlNode::Text(text) => text.value().trim().is_empty(),
                _ => false,
            })
    };
    structural(text)
        && elements(text).next().is_some()
        && elements(text).all(|item| {
            item.name().raw() == "v8:item"
                && structural(item)
                && elements(item).count() == 2
                && scalar(item, "v8:lang").is_some()
                && scalar(item, "v8:content").is_some()
        })
}

#[cfg(test)]
mod tests {
    use super::super::spreadsheet_source_input_equal;

    #[test]
    fn named_area_order_is_ignored_with_exact_names_and_bounds() {
        let document = |areas: &[(&str, u32)]| {
            let areas: String = areas
                .iter()
                .map(|(name, end_row)| {
                    format!(
                        r#"<namedItem xsi:type="NamedItemCells"><name>{name}</name><area><type>Rows</type><beginRow>0</beginRow><endRow>{end_row}</endRow><beginColumn>0</beginColumn><endColumn>0</endColumn></area></namedItem>"#,
                    )
                })
                .collect();
            format!(
                r#"<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">{areas}</document>"#,
            )
        };
        let source = document(&[("Zebra", 0), ("alpha", 1), ("ALPHA", 2)]);
        let exact = document(&[("alpha", 1), ("ALPHA", 2), ("Zebra", 0)]);
        let changed_bounds = document(&[("alpha", 1), ("ALPHA", 3), ("Zebra", 0)]);
        let removed_area = document(&[("alpha", 1), ("Zebra", 0)]);
        assert!(spreadsheet_source_input_equal(
            source.as_bytes(),
            exact.as_bytes()
        ));
        assert!(!spreadsheet_source_input_equal(
            source.as_bytes(),
            changed_bounds.as_bytes(),
        ));
        assert!(!spreadsheet_source_input_equal(
            source.as_bytes(),
            removed_area.as_bytes(),
        ));
    }
}
