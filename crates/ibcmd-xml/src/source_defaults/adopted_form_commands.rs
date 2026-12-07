//! EDT's detached BaseForm can retain an obsolete symbolic command name.
//! The native adopted control then carries the empty command tuple in both
//! snapshots, while the live button's actual binding belongs to the main form.

use std::collections::{BTreeMap, BTreeSet};

use super::{attr, elements, namespace, scalar};
use crate::{LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter};

const FORM_NS: &str = "http://v8.1c.ru/8.3/xcf/logform";
const LOCAL_COMMAND_PREFIX: &str = "Form.Command.";
const COMMAND_NAME: &str = "CommandName";

pub(super) type ItemIdentity<'a> = (&'a str, i64, &'a str);

pub(super) struct Control<'a> {
    pub(super) node: &'a XmlElement,
    pub(super) path: Vec<ItemIdentity<'a>>,
}

pub(super) fn form(root: &XmlElement) -> bool {
    root.name().raw() == "Form"
        && attr(root, "version") == Some("2.20")
        && namespace(root) == Some(FORM_NS)
}

pub(super) fn controls(root: &XmlElement) -> Option<Vec<Control<'_>>> {
    let mut controls = Vec::new();
    let mut pending = vec![(root, Vec::new())];
    while let Some((node, path)) = pending.pop() {
        for collection in elements(node) {
            match collection.name().local() {
                "ChildItems" => {
                    if collection.name().prefix().is_some() || namespace(collection).is_some() {
                        return None;
                    }
                    for item in elements(collection) {
                        add_control(item, &path, &mut controls, &mut pending)?;
                    }
                }
                "AutoCommandBar" | "ContextMenu" => {
                    add_control(collection, &path, &mut controls, &mut pending)?;
                }
                _ => {}
            }
        }
    }
    Some(controls)
}

fn add_control<'a>(
    node: &'a XmlElement,
    parent: &[ItemIdentity<'a>],
    controls: &mut Vec<Control<'a>>,
    pending: &mut Vec<(&'a XmlElement, Vec<ItemIdentity<'a>>)>,
) -> Option<()> {
    if node.name().prefix().is_some() || namespace(node).is_some() {
        return None;
    }
    let id = attr(node, "id")?.parse::<i64>().ok()?;
    let name = attr(node, "name").filter(|name| !name.is_empty())?;
    let mut path = parent.to_vec();
    path.push((node.name().raw(), id, name));
    controls.push(Control {
        node,
        path: path.clone(),
    });
    pending.push((node, path));
    Some(())
}

fn same_button<'xml>(controls: &[Control<'xml>], wanted: &Control<'_>) -> Option<&'xml XmlElement> {
    if wanted.node.name().raw() != "Button" {
        return None;
    }
    same_control(controls, wanted)
}

fn same_control<'xml>(
    controls: &[Control<'xml>],
    wanted: &Control<'_>,
) -> Option<&'xml XmlElement> {
    matching_control(controls, wanted).map(|candidate| candidate.node)
}

pub(super) fn matching_control<'scope, 'xml>(
    controls: &'scope [Control<'xml>],
    wanted: &Control<'_>,
) -> Option<&'scope Control<'xml>> {
    let &(_, id, _) = wanted.path.last()?;
    if id <= 0 {
        return None;
    }
    let candidate = unique_control_at_path(controls, &wanted.path)?;
    (1..wanted.path.len())
        .all(|depth| unique_control_at_path(controls, &wanted.path[..depth]).is_some())
        .then_some(candidate)
}

fn unique_control_at_path<'scope, 'xml>(
    controls: &'scope [Control<'xml>],
    path: &[ItemIdentity<'_>],
) -> Option<&'scope Control<'xml>> {
    let &(_, id, name) = path.last()?;
    let mut candidates = controls.iter().filter(|candidate| {
        candidate
            .path
            .last()
            .is_some_and(|&(_, other_id, other_name)| other_id == id || other_name == name)
    });
    let candidate = candidates.next()?;
    (candidates.next().is_none() && candidate.path == path).then_some(candidate)
}

fn commands(root: &XmlElement) -> Option<Vec<(&str, i64)>> {
    let mut containers = elements(root).filter(|node| node.name().local() == "Commands");
    let Some(container) = containers.next() else {
        return Some(Vec::new());
    };
    if containers.next().is_some()
        || container.name().prefix().is_some()
        || namespace(container).is_some()
    {
        return None;
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    elements(container)
        .map(|command| {
            let name = attr(command, "name").filter(|name| !name.is_empty())?;
            let id = attr(command, "id")?.parse::<i64>().ok()?;
            (command.name().raw() == "Command"
                && namespace(command).is_none()
                && ids.insert(id)
                && names.insert(name))
            .then_some((name, id))
        })
        .collect()
}

fn has_command(node: &XmlElement) -> bool {
    elements(node).any(|element| element.name().local() == COMMAND_NAME)
}

fn local_command(button: &XmlElement) -> Option<&str> {
    command_value(button)?.strip_prefix(LOCAL_COMMAND_PREFIX)
}

fn command_value(button: &XmlElement) -> Option<&str> {
    let mut fields = elements(button).filter(|node| node.name().local() == COMMAND_NAME);
    let field = fields.next()?;
    if fields.next().is_some() || field.name().raw() != COMMAND_NAME || namespace(field).is_some() {
        return None;
    }
    scalar(button, COMMAND_NAME)
}

pub(super) fn snapshot(root: &XmlElement) -> Option<Option<&XmlElement>> {
    let mut snapshots = elements(root).filter(|node| node.name().local() == "BaseForm");
    let Some(snapshot) = snapshots.next() else {
        return Some(None);
    };
    (snapshots.next().is_none()
        && snapshot.name().raw() == "BaseForm"
        && namespace(snapshot).is_none())
    .then_some(Some(snapshot))
}

/// Designer emits a native empty button command tuple as `CommandName=0`.
/// EDT instead omits the property. Complete only the missing source value
/// when the identical readback control has the measured zero. A real command
/// on the matching main form is free to remain inherited by this button.
pub fn project_implicit_button_command_names(expected: &[u8], actual: &[u8]) -> Option<Vec<u8>> {
    project_button_command_readback(expected, actual, |source, actual, _, _| {
        (!has_command(source) && command_value(actual) == Some("0")).then(|| "0".into())
    })
}

/// Designer uses an `item-id:uuid` spelling for a button whose table excludes
/// that command. Check both the exclusion and the exact physical target.
pub fn project_excluded_table_button_command_names(
    expected: &[u8],
    actual: &[u8],
    table_command_uuid: impl Fn(Option<&str>, &str) -> Option<&'static str>,
) -> Option<Vec<u8>> {
    project_button_command_readback(expected, actual, |source, actual, own, readback| {
        let (owner, command) = command_value(source)?
            .strip_prefix("Form.Item.")?
            .rsplit_once(".StandardCommand.")?;
        let table = own.iter().find(|candidate| {
            candidate
                .path
                .last()
                .is_some_and(|&(tag, _, name)| tag == "Table" && name == owner)
        })?;
        let &(_, id, _) = table.path.last()?;
        let source_table = same_control(own, table)?;
        let actual_table = same_control(readback, table)?;
        if !table_excludes(source_table, command) || !table_excludes(actual_table, command) {
            return None;
        }
        let uuid = table_command_uuid(scalar(source_table, "DataPath"), command)?;
        let value = format!("{id}:{uuid}");
        (command_value(actual) == Some(value.as_str())).then_some(value)
    })
}

fn table_excludes(table: &XmlElement, command: &str) -> bool {
    let mut sets = elements(table).filter(|node| node.name().local() == "CommandSet");
    let Some(set) = sets.next() else {
        return false;
    };
    sets.next().is_none()
        && set.name().raw() == "CommandSet"
        && set.attributes().is_empty()
        && elements(set).any(|entry| {
            entry.name().raw() == "ExcludedCommand"
                && entry.attributes().is_empty()
                && matches!(entry.children(), [XmlNode::Text(text)] if text.value() == command)
        })
}

fn project_button_command_readback(
    expected: &[u8],
    actual: &[u8],
    command_projection: impl Fn(
        &XmlElement,
        &XmlElement,
        &[Control<'_>],
        &[Control<'_>],
    ) -> Option<String>,
) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let actual = XmlReader::from_slice(actual).ok()?;
    if !form(expected.root()) || !form(actual.root()) {
        return None;
    }
    let mut scopes = vec![(expected.root(), actual.root())];
    if let (Some(source), Some(readback)) = (snapshot(expected.root())?, snapshot(actual.root())?) {
        scopes.push((source, readback));
    }
    let mut replacements = BTreeMap::new();
    for (source, readback) in scopes {
        let source = controls(source)?;
        let readback = controls(readback)?;
        for control in &source {
            if same_button(&source, control).is_none() {
                continue;
            }
            let Some(target) = same_button(&readback, control) else {
                continue;
            };
            if let Some(value) = command_projection(control.node, target, &source, &readback) {
                replacements.insert(control.node as *const XmlElement, (target, value));
            }
        }
    }
    if replacements.is_empty() {
        return None;
    }
    let root = rewrite(expected.root(), &|node, children| {
        if let Some((readback, value)) = replacements.get(&(node as *const XmlElement)) {
            if has_command(node) {
                write_command_value(children, value);
            } else {
                super::complete(children, Some(readback), COMMAND_NAME, value);
            }
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

/// Surface the native zero command for an unresolved name in an embedded
/// snapshot. The caller supplies the main form resolved by the adopted form's
/// exact metadata UUID, never by the file name alone.
pub fn project_stale_base_form_commands(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    let own = XmlReader::from_slice(expected).ok()?;
    let main = XmlReader::from_slice(inherited).ok()?;
    if !form(own.root()) || !form(main.root()) {
        return None;
    }
    let snapshot = snapshot(own.root())??;
    let own_commands = commands(own.root())?;
    let snapshot_commands = commands(snapshot)?;
    let main_commands = commands(main.root())?;
    let own_controls = controls(own.root())?;
    let snapshot_controls = controls(snapshot)?;
    let main_controls = controls(main.root())?;
    let mut replacements = BTreeSet::new();
    for button in &snapshot_controls {
        let Some(stale) = local_command(button.node) else {
            continue;
        };
        let Some(own_button) = same_button(&own_controls, button) else {
            continue;
        };
        if has_command(own_button) || same_button(&snapshot_controls, button).is_none() {
            continue;
        }
        let Some(current) = same_button(&main_controls, button).and_then(local_command) else {
            continue;
        };
        if own_commands
            .iter()
            .chain(&snapshot_commands)
            .chain(&main_commands)
            .any(|&(name, _)| stale == name)
        {
            continue;
        }
        if main_commands.iter().any(|&(name, id)| {
            name == current
                && id > 0
                && own_commands
                    .iter()
                    .chain(&snapshot_commands)
                    .all(|&(other_name, other_id)| other_name != name && other_id != id)
        }) {
            replacements.insert(own_button as *const XmlElement);
            replacements.insert(button.node as *const XmlElement);
        }
    }
    if replacements.is_empty() {
        return None;
    }
    let expected = own.with_root(rewrite(own.root(), &|node, children| {
        if replacements.contains(&(node as *const XmlElement)) {
            write_empty_snapshot_command(node, children);
        }
    }));
    XmlWriter::to_vec(&expected, LexicalPolicy::Preserve).ok()
}

pub(super) fn rewrite(
    node: &XmlElement,
    project: &impl Fn(&XmlElement, &mut Vec<XmlNode>),
) -> XmlElement {
    let mut children = node
        .children()
        .iter()
        .map(|child| match child {
            XmlNode::Element(element) => XmlNode::Element(rewrite(element, project)),
            _ => child.clone(),
        })
        .collect::<Vec<_>>();
    project(node, &mut children);
    node.with_children(children)
}

fn write_empty_snapshot_command(node: &XmlElement, children: &mut Vec<XmlNode>) {
    if has_command(node) {
        write_command_value(children, "0");
    } else {
        let field = XmlElement::with_parts(
            QName::new(COMMAND_NAME).expect("static form property"),
            Vec::new(),
            vec![XmlNode::text("0")],
        );
        // The reader emits a button's command before its parameter and services.
        let insert_at = children.iter().position(|child| {
            matches!(child, XmlNode::Element(element)
                if matches!(element.name().raw(), "Parameter" | "DataPath" | "Title" | "ToolTip" | "Picture" | "ExtendedTooltip"))
        }).unwrap_or(children.len());
        children.insert(insert_at, XmlNode::Element(field));
    }
}

fn write_command_value(children: &mut [XmlNode], value: &str) {
    for child in children {
        if let XmlNode::Element(element) = child
            && element.name().raw() == COMMAND_NAME
        {
            *element = element.with_children(vec![XmlNode::text(value)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equal_ignoring_source_formatting;

    fn sample(command: &str) -> Vec<u8> {
        let button = format!(
            r#"<ChildItems><Button name="OpenItem" id="2"><Type>UsualButton</Type>{command}<ExtendedTooltip name="Tip" id="3"/></Button></ChildItems>"#,
        );
        format!(
            r#"<Form xmlns="{FORM_NS}" version="2.20">{button}<BaseForm>{button}</BaseForm></Form>"#,
        ).into_bytes()
    }

    #[test]
    fn native_zero_completes_only_omitted_button_commands() {
        let source = sample("");
        let rendered = sample("<CommandName>0</CommandName>");
        let projected = project_implicit_button_command_names(&source, &rendered).unwrap();
        assert!(equal_ignoring_source_formatting(&projected, &rendered));
        assert!(project_implicit_button_command_names(&rendered, &source).is_none());
        assert!(
            project_implicit_button_command_names(
                &source,
                &sample("<CommandName>Form.Command.Open</CommandName>")
            )
            .is_none()
        );
        assert!(
            project_implicit_button_command_names(
                &sample("<CommandName>Form.Command.Open</CommandName>"),
                &rendered
            )
            .is_none()
        );
        assert!(
            project_implicit_button_command_names(
                &source,
                &sample("<CommandName>0</CommandName><CommandName>0</CommandName>")
            )
            .is_none()
        );
        let moved = String::from_utf8(rendered)
            .unwrap()
            .replace("id=\"2\"", "id=\"8\"");
        assert!(project_implicit_button_command_names(&source, moved.as_bytes()).is_none());
    }

    #[test]
    fn excluded_table_command_must_keep_its_exact_native_target() {
        const UUID: &str = "88078230-1f6b-415f-99e4-ad2ff73810cf";
        let sample = |command: &str| {
            format!(
                r#"<Form xmlns="{FORM_NS}" version="2.20"><ChildItems><Table name="List" id="1"><DataPath>List</DataPath><CommandSet><ExcludedCommand>CopyToClipboard</ExcludedCommand></CommandSet><ChildItems><Button name="CopyButton" id="2"><CommandName>{command}</CommandName></Button></ChildItems></Table></ChildItems></Form>"#,
            )
        };
        let source = sample("Form.Item.List.StandardCommand.CopyToClipboard");
        let actual = sample(&format!("1:{UUID}"));
        let resolve = |path: Option<&str>, name: &str| {
            (path == Some("List") && name == "CopyToClipboard").then_some(UUID)
        };
        let projected = project_excluded_table_button_command_names(
            source.as_bytes(),
            actual.as_bytes(),
            resolve,
        )
        .unwrap();
        assert!(equal_ignoring_source_formatting(
            &projected,
            actual.as_bytes()
        ));
        for mismatched in [
            sample(&format!("2:{UUID}")),
            sample("1:11111111-1111-4111-8111-111111111111"),
            actual.replace("<ExcludedCommand>CopyToClipboard</ExcludedCommand>", ""),
        ] {
            assert!(
                project_excluded_table_button_command_names(
                    source.as_bytes(),
                    mismatched.as_bytes(),
                    resolve,
                )
                .is_none()
            );
        }
    }
}
