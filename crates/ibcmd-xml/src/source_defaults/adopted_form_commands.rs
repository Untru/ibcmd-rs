//! EDT's detached BaseForm can retain an obsolete symbolic command name.
//! The native adopted control then carries the empty command tuple in both
//! snapshots, while the live button's actual binding belongs to the main form.

use std::collections::BTreeSet;

use super::{attr, elements, namespace, scalar};
use crate::{LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter};

const FORM_NS: &str = "http://v8.1c.ru/8.3/xcf/logform";
const LOCAL_COMMAND_PREFIX: &str = "Form.Command.";
const COMMAND_NAME: &str = "CommandName";

type ItemIdentity<'a> = (&'a str, i64, &'a str);

struct Control<'a> {
    node: &'a XmlElement,
    path: Vec<ItemIdentity<'a>>,
}

fn form(root: &XmlElement) -> bool {
    root.name().raw() == "Form"
        && attr(root, "version") == Some("2.20")
        && namespace(root) == Some(FORM_NS)
}

fn controls(root: &XmlElement) -> Option<Vec<Control<'_>>> {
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

fn same_button<'a>(controls: &'a [Control<'_>], wanted: &Control<'_>) -> Option<&'a XmlElement> {
    let &(tag, id, name) = wanted.path.last()?;
    if tag != "Button" || id <= 0 {
        return None;
    }
    let mut candidates = controls.iter().filter(|candidate| {
        candidate
            .path
            .last()
            .is_some_and(|&(_, other_id, other_name)| other_id == id || other_name == name)
    });
    let candidate = candidates.next()?;
    (candidates.next().is_none() && candidate.path == wanted.path).then_some(candidate.node)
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
    let mut fields = elements(button).filter(|node| node.name().local() == COMMAND_NAME);
    let field = fields.next()?;
    if fields.next().is_some() || field.name().raw() != COMMAND_NAME || namespace(field).is_some() {
        return None;
    }
    scalar(button, COMMAND_NAME)?.strip_prefix(LOCAL_COMMAND_PREFIX)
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
    let mut snapshots = elements(own.root()).filter(|node| node.name().local() == "BaseForm");
    let snapshot = snapshots.next()?;
    if snapshots.next().is_some()
        || snapshot.name().raw() != "BaseForm"
        || namespace(snapshot).is_some()
    {
        return None;
    }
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
    let expected = own.with_root(rewrite(own.root(), &replacements));
    XmlWriter::to_vec(&expected, LexicalPolicy::Preserve).ok()
}

fn rewrite(node: &XmlElement, replacements: &BTreeSet<*const XmlElement>) -> XmlElement {
    let target = replacements.contains(&(node as *const XmlElement));
    let mut children = node
        .children()
        .iter()
        .map(|child| match child {
            XmlNode::Element(element) if target && element.name().raw() == COMMAND_NAME => {
                XmlNode::Element(element.with_children(vec![XmlNode::text("0")]))
            }
            XmlNode::Element(element) => XmlNode::Element(rewrite(element, replacements)),
            _ => child.clone(),
        })
        .collect::<Vec<_>>();
    if target && !has_command(node) {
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
    node.with_children(children)
}
