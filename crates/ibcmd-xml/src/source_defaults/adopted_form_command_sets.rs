//! An adopted table with no local data path exposes no authored command exclusions.
use std::collections::BTreeSet;

use super::adopted_form_commands::{controls, form, matching_control, rewrite, snapshot};
use super::adopted_form_data_paths::{
    attributes, data_path, field, has_native_type_prefixes, is_dynamic_list,
};
use super::{attr, elements, scalar};
use crate::{LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const COMMAND_SET: &str = "CommandSet";

/// Verified root exclusions from the dynamic-list command grid. EDT's
/// FormStandardCommandHelper maps these names and the form inferrer only
/// promotes them for an eligible main attribute. Unrecognized spellings
/// still reach the normal compiler validation.
const PROMOTED_DYNAMIC_LIST_COMMANDS: &[&str] = &[
    "CancelSearch",
    "Change",
    "ChangeHistory",
    "Choose",
    "Copy",
    "Create",
    "CreateByParameter",
    "CreateFolder",
    "Delete",
    "DynamicListStandardSettings",
    "Find",
    "FindByCurrentValue",
    "GetURL",
    "HierarchicalList",
    "LevelDown",
    "LevelUp",
    "List",
    "ListSettings",
    "LoadDynamicListSettings",
    "MoveItem",
    "OutputList",
    "Post",
    "Refresh",
    "SaveDynamicListSettings",
    "SetDateInterval",
    "SetDeletionMark",
    "ShowMultipleSelection",
    "Tree",
    "UndoPosting",
];

#[derive(Clone, Copy)]
struct Declaration<'a>(&'a str, i64, &'a XmlElement);

fn main_declaration<'a>(
    attributes: &[(&'a str, i64, &'a XmlElement)],
) -> Option<Option<Declaration<'a>>> {
    let mut marked = None;
    for &(name, id, attribute) in attributes {
        if field(attribute, "MainAttribute")?.is_none() {
            continue;
        }
        match scalar(attribute, "MainAttribute")? {
            "false" | "0" => {}
            "true" | "1" if id > 0 && marked.is_none() => {
                marked = Some(Declaration(name, id, attribute))
            }
            _ => return None,
        }
    }
    Some(marked)
}

/// The EDT inferrer creates an auto-adopted main declaration with adopted
/// false when it is absent from the edited form and comes from the main form.
/// Its DynamicList cannot promote table commands to the form. Both root
/// exclusion writers use the live extension's available commands.
pub fn project_inherited_root_command_sets(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let inherited = XmlReader::from_slice(inherited).ok()?;
    let active = expected.root();
    let main = inherited.root();
    if !form(active) || !form(main) || !has_native_type_prefixes(main) {
        return None;
    }
    let base = snapshot(active)??;
    if attr(base, "version").is_some_and(|version| version != "2.20") {
        return None;
    }
    let Declaration(main_name, main_id, main_attribute) = main_declaration(&attributes(main)?)??;
    if !is_dynamic_list(main_attribute) {
        return None;
    }
    for scope in [active, base] {
        let local = attributes(scope)?;
        if main_declaration(&local)?.is_some()
            || local
                .iter()
                .any(|&(name, id, _)| name == main_name || id == main_id)
        {
            return None;
        }
    }
    let mut children = active.children().to_vec();
    let mut changed = filter_root_set(active, &mut children);
    let mut base_children = base.children().to_vec();
    if filter_root_set(base, &mut base_children)
        && let Some(target) = children.iter_mut().find_map(|child| match child {
            XmlNode::Element(element) if element.name().raw() == "BaseForm" => Some(element),
            _ => None,
        })
    {
        *target = base.with_children(base_children);
        changed = true;
    }
    if !changed {
        return None;
    }
    let root = active.with_children(children);
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

fn filter_root_set(scope: &XmlElement, children: &mut Vec<XmlNode>) -> bool {
    let Some(names) = command_set(scope) else {
        return false;
    };
    let inherited = |name: &&str| PROMOTED_DYNAMIC_LIST_COMMANDS.contains(name);
    if !names.iter().any(inherited) {
        return false;
    }
    let Some(index) = children.iter().position(
        |child| matches!(child, XmlNode::Element(element) if element.name().raw() == COMMAND_SET),
    ) else {
        return false;
    };
    if names.iter().all(inherited) {
        remove_command_set(children, index);
        return true;
    }
    if let XmlNode::Element(set) = &mut children[index] {
        let mut members = set.children().to_vec();
        members.retain(|child| {
            !matches!(child, XmlNode::Element(item)
                if matches!(item.children(), [XmlNode::Text(name)] if PROMOTED_DYNAMIC_LIST_COMMANDS.contains(&name.value())))
        });
        *set = set.with_children(members);
    }
    true
}

fn remove_command_set(children: &mut Vec<XmlNode>, index: usize) {
    children.remove(index);
    if index > 0
        && matches!(&children[index - 1], XmlNode::Text(text) if text.value().trim().is_empty())
    {
        children.remove(index - 1);
    }
}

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
        let Some(exclusions) = command_set(inherited.node) else {
            continue;
        };
        if command_set(active.node).as_ref() != Some(&exclusions) {
            continue;
        }
        if command_set(control.node).as_ref() != Some(&exclusions) {
            // A detached snapshot can already omit the unreachable table
            // exclusions. The live copy still reports the same inherited
            // set, even though neither extension layer has a data source.
            if matches!(field(control.node, COMMAND_SET), Some(None))
                && [own_path, base_path]
                    .into_iter()
                    .all(|path| matches!(path, None | Some("0")))
                && exclusions
                    .iter()
                    .all(|name| PROMOTED_DYNAMIC_LIST_COMMANDS.contains(name))
            {
                unbound.insert(active.node as *const _);
            }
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
            remove_command_set(children, index);
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

fn command_set(scope: &XmlElement) -> Option<Vec<&str>> {
    let set = field(scope, COMMAND_SET)??;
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
fn inherited_dynamic_list_only_excludes_available_root_commands() {
    use crate::equal_ignoring_source_formatting;

    let form = |body: &str| {
        format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" version="2.20">{body}</Form>"#
        )
    };
    let commands = |names: &[&str]| {
        let children = names
            .iter()
            .map(|n| format!("<ExcludedCommand>{n}</ExcludedCommand>"))
            .collect::<String>();
        format!("<CommandSet>{children}</CommandSet>")
    };
    let attribute = r#"<Attributes><Attribute name="List" id="1"><Type><v8:Type>cfg:DynamicList</v8:Type></Type><MainAttribute>true</MainAttribute></Attribute></Attributes>"#;
    let main = form(attribute);
    let inherited_set = commands(&["CancelSearch", "CustomizeForm", "Find", "RestoreValues"]);
    let empty_set = commands(&["Choose", "SetDeletionMark"]);
    let item = format!("<ChildItems><Table name='Lookup' id='4'>{empty_set}</Table></ChildItems>");
    let active = format!("{inherited_set}{item}<BaseForm version='2.20'>{empty_set}</BaseForm>");
    let source = form(&active);
    let expected = form(&format!(
        "{}{item}<BaseForm version='2.20'/>",
        commands(&["CustomizeForm", "RestoreValues"])
    ));
    let projected =
        project_inherited_root_command_sets(source.as_bytes(), main.as_bytes()).unwrap();
    assert!(equal_ignoring_source_formatting(
        &projected,
        expected.as_bytes()
    ));

    let settings = "<Attributes><ConditionalAppearance/></Attributes>";
    let source_with_settings = form(&format!(
        "{inherited_set}{settings}<BaseForm version='2.20'>{empty_set}{settings}</BaseForm>"
    ));
    let projected =
        project_inherited_root_command_sets(source_with_settings.as_bytes(), main.as_bytes())
            .unwrap();
    let expected = form(&format!(
        "{}{settings}<BaseForm version='2.20'>{settings}</BaseForm>",
        commands(&["CustomizeForm", "RestoreValues"])
    ));
    assert!(equal_ignoring_source_formatting(
        &projected,
        expected.as_bytes()
    ));
    for invalid in [
        "<ConditionalAppearance xmlns='urn:example'/>",
        "<ConditionalAppearance/><ConditionalAppearance/>",
        "<ConditionalAppearance id='1'/>",
    ] {
        let invalid = source_with_settings.replacen("<ConditionalAppearance/>", invalid, 1);
        assert!(project_inherited_root_command_sets(invalid.as_bytes(), main.as_bytes()).is_none());
    }

    let mixed = commands(&["Find", "TypoOrFutureCommand"]);
    let unknown = commands(&["TypoOrFutureCommand"]);
    let source_with_unknown = form(&format!(
        "{mixed}<BaseForm version='2.20'>{mixed}</BaseForm>"
    ));
    let expected = form(&format!(
        "{unknown}<BaseForm version='2.20'>{unknown}</BaseForm>"
    ));
    let projected =
        project_inherited_root_command_sets(source_with_unknown.as_bytes(), main.as_bytes())
            .unwrap();
    assert!(equal_ignoring_source_formatting(
        &projected,
        expected.as_bytes()
    ));
    assert!(project_inherited_root_command_sets(expected.as_bytes(), main.as_bytes()).is_none());

    let local = form(&format!("{attribute}{active}"));
    let rebound = form(&active.replace(
        "<BaseForm version='2.20'>",
        &format!("<BaseForm version='2.20'>{attribute}"),
    ));
    let conflict = form(&format!(
        "{}{active}",
        attribute.replace("<MainAttribute>true</MainAttribute>", "")
    ));
    let no_base = form(&inherited_set);
    let foreign_set = form(&active.replace("<CommandSet>", "<CommandSet xmlns='urn:foreign'>"));
    let non_list_main = main.replace("cfg:DynamicList", "cfg:DocumentObject.Order");
    for (input, main) in [
        (&local, &main),
        (&rebound, &main),
        (&conflict, &main),
        (&no_base, &main),
        (&foreign_set, &main),
        (&source, &non_list_main),
    ] {
        assert!(project_inherited_root_command_sets(input.as_bytes(), main.as_bytes()).is_none());
    }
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

    let detached = snapshot(&table("", ""));
    let without_snapshot_exclusions = form(&table("", set), &detached);
    let expected = form(&table("", ""), &detached);
    let projected = project_inherited_table_command_sets(
        without_snapshot_exclusions.as_bytes(),
        main.as_bytes(),
    )
    .unwrap();
    assert!(equal_ignoring_source_formatting(
        &projected,
        expected.as_bytes()
    ));
    let unsupported = without_snapshot_exclusions.replace("Change", "TypoOrFutureCommand");
    let main_with_unsupported = main.replace("Change", "TypoOrFutureCommand");
    assert!(
        project_inherited_table_command_sets(
            unsupported.as_bytes(),
            main_with_unsupported.as_bytes(),
        )
        .is_none()
    );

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
