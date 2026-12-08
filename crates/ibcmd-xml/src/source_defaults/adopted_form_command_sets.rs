//! An adopted table with no local data path exposes no authored command exclusions.
use std::collections::BTreeSet;

use super::adopted_form_commands::{controls, form, matching_control, rewrite, snapshot};
use super::adopted_form_data_paths::{data_path, field};
use super::{attr, elements};
use crate::{LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const COMMAND_SET: &str = "CommandSet";

/// Project unchanged inherited exclusions of unbound table controls. The
/// caller supplies the main form identified by the adopted descriptor UUID.
pub fn project_inherited_table_command_sets(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let main = XmlReader::from_slice(inherited).ok()?;
    if !form(expected.root()) || !form(main.root()) {
        return None;
    }
    let base = snapshot(expected.root())??;
    if attr(base, "version") != Some("2.20") {
        return None;
    }
    let own = controls(expected.root())?;
    let snapshot = controls(base)?;
    let main = controls(main.root())?;
    let mut unbound = BTreeSet::new();
    for control in &snapshot {
        if control.node.name().raw() != "Table" {
            continue;
        }
        let (Some(active), Some(inherited)) = (
            matching_control(&own, control),
            matching_control(&main, control),
        ) else {
            continue;
        };
        let (Some(own_path), Some(base_path), Some(Some(main_path))) = (
            data_path(active.node),
            data_path(control.node),
            data_path(inherited.node),
        ) else {
            continue;
        };
        if matching_control(&snapshot, control).is_none()
            || main_path == "0"
            || [own_path, base_path]
                .into_iter()
                .flatten()
                .any(|path| path != "0" && path != main_path)
        {
            continue;
        }
        let Some(exclusions) = command_set(control.node) else {
            continue;
        };
        if command_set(active.node).as_ref() != Some(&exclusions)
            || command_set(inherited.node).as_ref() != Some(&exclusions)
        {
            continue;
        }
        // FormExtensionService skips EXCLUDED_COMMANDS for a Table if it
        // cannot resolve its local data path. The inherited path remains on
        // the main form. Check each serialized scope independently.
        for (table, path) in [(active.node, own_path), (control.node, base_path)] {
            if matches!(path, None | Some("0")) {
                unbound.insert(table as *const _);
            }
        }
    }
    if unbound.is_empty() {
        return None;
    }
    let root = rewrite(expected.root(), &|node, children| {
        if unbound.contains(&(node as *const _))
            && let Some(index) = children.iter().position(
                |child| matches!(child, XmlNode::Element(element) if element.name().raw() == COMMAND_SET),
            )
        {
            children.remove(index);
            if index > 0
                && matches!(&children[index - 1], XmlNode::Text(text) if text.value().trim().is_empty())
            {
                children.remove(index - 1);
            }
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

fn command_set(table: &XmlElement) -> Option<Vec<&str>> {
    let set = field(table, COMMAND_SET)??;
    if !set.attributes().is_empty() {
        return None;
    }
    let items = elements(set)
        .map(|item| match item.children() {
            [XmlNode::Text(name)]
                if item.name().raw() == "ExcludedCommand"
                    && item.attributes().is_empty()
                    && !name.value().is_empty() =>
            {
                Some(name.value())
            }
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    (!items.is_empty()).then_some(items)
}

#[cfg(test)]
#[test]
fn only_unbound_tables_with_unchanged_exclusions_omit_the_command_set() {
    use crate::equal_ignoring_source_formatting;

    let table = |path: &str, set: &str| {
        format!("<ChildItems><Table name='Rows' id='6'>{path}{set}</Table></ChildItems>")
    };
    let form = |active: &str, snapshot: &str| {
        format!(
            "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' version='2.20'>{active}{snapshot}</Form>"
        )
    };
    let snapshot = |table: &str| format!("<BaseForm version='2.20'>{table}</BaseForm>");
    let path = "<DataPath>Rows</DataPath>";
    let set = "<CommandSet><ExcludedCommand>Change</ExcludedCommand></CommandSet>";
    let main = form(&table(path, set), "");
    let source = form(
        &table("", set),
        &snapshot(&table("<DataPath>0</DataPath>", set)),
    );
    let expected = source.replace(set, "");
    let projected =
        project_inherited_table_command_sets(source.as_bytes(), main.as_bytes()).unwrap();
    assert!(equal_ignoring_source_formatting(
        &projected,
        expected.as_bytes()
    ));

    let active_bound = form(&table(path, set), &snapshot(&table("", set)));
    let expected = form(&table(path, set), &snapshot(&table("", "")));
    let projected =
        project_inherited_table_command_sets(active_bound.as_bytes(), main.as_bytes()).unwrap();
    assert!(equal_ignoring_source_formatting(
        &projected,
        expected.as_bytes()
    ));
    for changed in [
        form(&table(path, set), &snapshot(&table(path, set))),
        active_bound.replace("<DataPath>Rows", "<DataPath>Other"),
        source.replacen("id='6'", "id='7'", 1),
        source.replacen("Change", "Refresh", 1),
        source.replacen("<CommandSet>", "<CommandSet xmlns='urn:foreign'>", 1),
        source.replacen(
            "<ExcludedCommand>",
            "<ExcludedCommand xmlns='urn:foreign'>",
            1,
        ),
    ] {
        assert!(
            project_inherited_table_command_sets(changed.as_bytes(), main.as_bytes()).is_none()
        );
    }
}
