//! Compare the expected form with the platform's exported handler lists.
//! Preserve any collection with unknown handler content.

use super::*;
use ibcmd_form_schema::embedded_spreadsheet::FORM_NAMESPACE;
use ibcmd_form_schema::{
    FORM_EVENT_CALL_TYPE_ATTRIBUTE, FORM_EVENT_ELEMENT, FormCommandActionCallType,
    FormCommandSchema, FormControlKind, FormHandlerSlots,
};

/// The rules one form gives the handler lists it writes back.
#[derive(Clone, Copy)]
pub struct FormHandlerListRules {
    /// The form spells every element's `callType`: an extension's adopted form
    /// does, an ordinary form writes the same elements without it.
    pub spell_call_types: bool,
    /// A command keeps a single slot, the 8.5.4 ordinary form's rule.
    pub one_slot_commands: bool,
}

/// Return None for an unsupported or unchanged source.
pub fn project_form_handler_slots(expected: &[u8], rules: FormHandlerListRules) -> Option<Vec<u8>> {
    project_form_handler_slots_with_losses(expected, rules).map(|result| result.xml)
}

/// One named binding omitted from the exported list.
pub enum DroppedHandler {
    Command { command: String, handler: String },
    Event { event: String, handler: String },
}

pub struct HandlerProjection {
    pub xml: Vec<u8>,
    pub dropped: Vec<DroppedHandler>,
}

#[derive(Default)]
struct Changes {
    changed: bool,
    dropped: Vec<DroppedHandler>,
}

pub fn project_form_handler_slots_with_losses(
    expected: &[u8],
    rules: FormHandlerListRules,
) -> Option<HandlerProjection> {
    let document = XmlReader::from_slice(expected).ok()?;
    let root = document.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some(FORM_NAMESPACE)
        || !attr(root, "version").is_some_and(ibcmd_form_schema::supports_form_xml_version)
        || root
            .attributes()
            .iter()
            .any(|attribute| match attribute.kind() {
                AttributeKind::Namespace(_) => false,
                AttributeKind::Ordinary(name) => name.raw() != "version",
            })
    {
        return None;
    }
    let mut changes = Changes::default();
    let projected = project_element(root, "", rules, &mut changes)?;
    if !changes.changed {
        return None;
    }
    let xml = crate::XmlWriter::to_vec(
        &document.with_root(projected),
        crate::LexicalPolicy::Preserve,
    )
    .ok()?;
    Some(HandlerProjection {
        xml,
        dropped: changes.dropped,
    })
}

/// The handler list an element holds.
#[derive(Clone, Copy)]
enum HandlerList {
    /// A command's `<Action>` elements: one list.
    Command,
    /// An `<Events>` container's `<Event>` elements: one list per event name.
    Events,
}

impl HandlerList {
    /// The tag of the list's handler elements.
    const fn tag(self) -> &'static str {
        match self {
            Self::Command => FormCommandSchema::ACTION_XML_NAME,
            Self::Events => FORM_EVENT_ELEMENT,
        }
    }

    /// The list the element holds, from its tag and its parent's.
    fn of(tag: &str, parent: &str) -> Option<Self> {
        match (tag, parent) {
            ("Command", "Commands") => Some(Self::Command),
            ("Events", owner) if event_owner(owner) => Some(Self::Events),
            _ => None,
        }
    }
}

fn event_owner(tag: &str) -> bool {
    matches!(tag, "Form" | "BaseForm" | "Column") || FormControlKind::from_xml_tag(tag).is_some()
}

// Only descend along form paths. Every ancestor already has the form's
// default namespace, so a local rebinding ends the walk.
fn form_child(parent: &str, child: &XmlElement) -> bool {
    if child.name().prefix().is_some() || namespace(child).is_some_and(|ns| ns != FORM_NAMESPACE) {
        return false;
    }
    let tag = child.name().raw();
    match (parent, tag) {
        ("Form", "BaseForm")
        | ("Form" | "BaseForm", "Commands" | "AutoCommandBar")
        | ("Commands", "Command") => true,
        ("ChildItems", _) => FormControlKind::from_xml_tag(tag).is_some(),
        ("Table", "Columns") | ("Columns", "Column") => true,
        (_, "ChildItems" | "Events") => event_owner(parent),
        (
            _,
            "ExtendedTooltip"
            | "ContextMenu"
            | "AutoCommandBar"
            | "SearchStringAddition"
            | "ViewStatusAddition"
            | "SearchControlAddition",
        ) => !matches!(parent, "Form" | "BaseForm") && event_owner(parent),
        _ => false,
    }
}

/// The element with its handler lists projected; every other element is
/// copied as it stands.
fn project_element(
    node: &XmlElement,
    parent: &str,
    rules: FormHandlerListRules,
    changes: &mut Changes,
) -> Option<XmlElement> {
    let tag = node.name().raw();
    let children = match HandlerList::of(tag, parent) {
        Some(list) => project_handler_list(node, list, rules, changes)?,
        None => {
            let mut children = Vec::with_capacity(node.children().len());
            for child in node.children() {
                children.push(match child {
                    XmlNode::Element(element) if form_child(tag, element) => {
                        let projected = project_element(element, tag, rules, changes)?;
                        if projected.name().raw() == "Events"
                            && projected.attributes().is_empty()
                            && projected.children().iter().all(blank)
                        {
                            changes.changed = true;
                            continue;
                        }
                        XmlNode::Element(projected)
                    }
                    other => other.clone(),
                });
            }
            if children.len() != node.children().len() && children.iter().all(blank) {
                children.clear();
            }
            children
        }
    };
    Some(node.with_children(children))
}

type Binding<'a> = (Option<FormCommandActionCallType>, &'a str);

fn source_handler(element: &XmlElement, list: HandlerList) -> Option<(&str, Binding<'_>)> {
    let mut name = "";
    let mut call_type = None;
    for attribute in element.attributes() {
        let AttributeKind::Ordinary(key) = attribute.kind() else {
            return None;
        };
        match key.raw() {
            FORM_EVENT_CALL_TYPE_ATTRIBUTE => {
                call_type = Some(FormCommandActionCallType::from_xml(attribute.value())?);
            }
            "name" if matches!(list, HandlerList::Events) => name = attribute.value(),
            _ => return None,
        }
    }
    if matches!(list, HandlerList::Events) && name.is_empty() {
        return None;
    }
    // The handler is the element's whole text, as the writer reads it.
    let handler = match element.children() {
        [] => "",
        [XmlNode::Text(text)] => text.value().trim(),
        _ => return None,
    };
    Some((name, (call_type, handler)))
}

#[derive(Default)]
struct HandlerGroup<'a> {
    positions: Vec<usize>,
    bindings: Vec<Binding<'a>>,
}

fn project_handler_list(
    node: &XmlElement,
    list: HandlerList,
    rules: FormHandlerListRules,
    changes: &mut Changes,
) -> Option<Vec<XmlNode>> {
    let mut groups = std::collections::BTreeMap::<_, HandlerGroup>::new();
    let mut last = None;
    let mut interleaved = false;
    for (index, child) in node.children().iter().enumerate() {
        let XmlNode::Element(element) = child else {
            continue;
        };
        if element.name().raw() != list.tag()
            || namespace(element).is_some_and(|ns| ns != FORM_NAMESPACE)
        {
            continue;
        }
        let Some((name, binding)) = source_handler(element, list) else {
            return Some(node.children().to_vec());
        };
        let group = groups.entry(name).or_default();
        interleaved |= !group.positions.is_empty() && last != Some(name);
        last = Some(name);
        group.positions.push(index);
        group.bindings.push(binding);
    }
    // The first position fixes the group's order, even for A, B, A.
    let mut replacements = std::collections::BTreeMap::new();
    for (name, group) in groups {
        let bindings = group.bindings.iter().copied();
        let slots = match list {
            HandlerList::Command if rules.one_slot_commands => {
                FormHandlerSlots::from_last_action(bindings)
            }
            HandlerList::Command => FormHandlerSlots::from_command_actions(bindings),
            HandlerList::Events => FormHandlerSlots::from_event_actions(bindings),
        };
        let exported = slots.exported_actions(rules.spell_call_types);
        if !interleaved && exported == group.bindings {
            continue;
        }
        changes.changed = true;
        // Subtract the exported names as a multiset within this command or
        // event. Reordering and omitted callType attributes lose no handlers.
        let mut kept: Vec<_> = exported.iter().map(|&(_, handler)| handler).collect();
        for &(_, handler) in group.bindings.iter().rev() {
            if handler.is_empty() {
                continue;
            }
            if let Some(index) = kept.iter().position(|&value| value == handler) {
                kept.swap_remove(index);
                continue;
            }
            changes.dropped.push(match list {
                HandlerList::Command => DroppedHandler::Command {
                    command: attr(node, "name").unwrap_or_default().to_owned(),
                    handler: handler.to_owned(),
                },
                HandlerList::Events => DroppedHandler::Event {
                    event: name.to_owned(),
                    handler: handler.to_owned(),
                },
            });
        }
        let mut elements = Vec::new();
        for binding in exported {
            elements.push(handler_element(list, name, binding)?);
        }
        for position in group.positions {
            replacements.insert(position, std::mem::take(&mut elements));
        }
    }
    if replacements.is_empty() {
        return Some(node.children().to_vec());
    }
    let mut children = Vec::with_capacity(node.children().len());
    for (index, child) in node.children().iter().enumerate() {
        if let Some(elements) = replacements.remove(&index) {
            children.extend(elements);
        } else {
            children.push(child.clone());
        }
    }
    if children.iter().all(blank) {
        children.clear();
    }
    Some(children)
}

fn handler_element(
    list: HandlerList,
    name: &str,
    (call_type, handler): Binding<'_>,
) -> Option<XmlNode> {
    let mut attributes = Vec::with_capacity(2);
    if matches!(list, HandlerList::Events) {
        attributes.push(Attribute::ordinary(QName::new("name").ok()?, name));
    }
    if let Some(call_type) = call_type {
        attributes.push(Attribute::ordinary(
            QName::new(FORM_EVENT_CALL_TYPE_ATTRIBUTE).ok()?,
            call_type.xml_name(),
        ));
    }
    Some(XmlNode::Element(XmlElement::with_parts(
        QName::new(list.tag()).ok()?,
        attributes,
        vec![XmlNode::text(handler)],
    )))
}

/// Whether a node is whitespace only.
fn blank(node: &XmlNode) -> bool {
    matches!(node, XmlNode::Text(text)
        if text.value().bytes().all(|byte| byte.is_ascii_whitespace()))
}
