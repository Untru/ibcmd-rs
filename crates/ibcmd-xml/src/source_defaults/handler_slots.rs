//! The handler lists a source `Form.xml` gets back from the platform.
//!
//! A command's `<Action>` list and an event's `<Event>` list hold the handlers
//! the platform *stores*, not the ones it writes back: the slots collapse (the
//! last element of a slot wins, an empty element clears a command's primary
//! slot or is ignored, an event that names no handler is not stored), and the
//! export writes the primary slot first and then `After`, each element with
//! the call type of its own slot. A command of an 8.5.4 (Designer XML 2.22)
//! ordinary form keeps a single slot instead.
//!
//! This module projects a source list onto the list the platform exports, so
//! an extension form's readback can be compared with the source it was
//! compiled from. It projects the *expected* source only: the exported side is
//! never touched, and a document whose lists already have the exported shape
//! is returned as `None` -- no rewrite at all.
//!
//! The slots themselves are [`FormHandlerSlots`], measured over
//! `crates/ibcmd-form-writer/tests/fixtures/handler-slots`; which of the rules
//! a form takes is its caller's decision, because only the form writer knows
//! whether the source is an extension's adopted form and its dialect.

use super::*;
use ibcmd_form_schema::embedded_spreadsheet::FORM_NAMESPACE;
use ibcmd_form_schema::{
    FORM_EVENT_CALL_TYPE_ATTRIBUTE, FORM_EVENT_ELEMENT, FormCommandActionCallType,
    FormCommandSchema, FormHandlerSlots,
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

/// The document with every handler list replaced by the list the platform
/// writes back for it, or `None` when nothing changes or the document is not
/// a form this rule was measured on.
///
/// Every `<Action>` of a form command and every `<Event>` of every `<Events>`
/// container outside `<BaseForm>` is read as the rule reads it; a list holding
/// a record the rule does not know (an unknown `callType`, an unknown
/// attribute, a child element, a prefixed tag) is left as it is.
pub fn project_form_handler_slots(expected: &[u8], rules: FormHandlerListRules) -> Option<Vec<u8>> {
    let document = XmlReader::from_slice(expected).ok()?;
    let root = document.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some(FORM_NAMESPACE)
        || !matches!(attr(root, "version"), Some("2.20" | "2.21" | "2.22"))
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
    let mut changed = false;
    let projected = project_element(root, "", rules, &mut changed)?;
    if !changed {
        return None;
    }
    crate::XmlWriter::to_vec(
        &document.with_root(projected),
        crate::LexicalPolicy::Preserve,
    )
    .ok()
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
            ("Events", _) => Some(Self::Events),
            _ => None,
        }
    }
}

/// The element with its handler lists projected; every other element is
/// copied as it stands.
fn project_element(
    node: &XmlElement,
    parent: &str,
    rules: FormHandlerListRules,
    changed: &mut bool,
) -> Option<XmlElement> {
    let tag = node.name().raw();
    if parent == "Form" && tag == "BaseForm" {
        // The base form is another stored body with handler lists of its own.
        return Some(node.clone());
    }
    let children = match HandlerList::of(tag, parent) {
        Some(list) => project_handler_list(node, list, rules, changed)?,
        None => {
            let mut children = Vec::with_capacity(node.children().len());
            for child in node.children() {
                children.push(match child {
                    XmlNode::Element(element) => {
                        XmlNode::Element(project_element(element, tag, rules, changed)?)
                    }
                    other => other.clone(),
                });
            }
            children
        }
    };
    Some(node.with_children(children))
}

/// One handler element as the rule reads it.
struct SourceHandler<'a> {
    /// The event name an `<Event>`'s `name` attribute spells.
    name: &'a str,
    call_type: Option<FormCommandActionCallType>,
    handler: &'a str,
}

impl SourceHandler<'_> {
    /// The element as the resolvers take it.
    fn binding(&self) -> (Option<FormCommandActionCallType>, &str) {
        (self.call_type, self.handler)
    }
}

/// The element as one of the rule's handler records, or `None` when it is not
/// one this rule knows: another tag, an unknown or namespaced attribute, an
/// unknown call type, an event without a name, or a child element.
fn source_handler(element: &XmlElement, list: HandlerList) -> Option<SourceHandler<'_>> {
    if element.name().raw() != list.tag() {
        return None;
    }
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
    Some(SourceHandler {
        name,
        call_type,
        handler,
    })
}

/// One list of handler elements: a command's actions, or the elements of one
/// event name.
struct HandlerGroup<'a> {
    /// The event name the group belongs to; empty for a command.
    name: &'a str,
    /// The child index the group's first element stands at.
    start: usize,
    /// The child index its last element stands at.
    end: usize,
    /// The child index of each of its elements, in document order.
    positions: Vec<usize>,
    handlers: Vec<SourceHandler<'a>>,
}

/// The children of `node` with each handler list replaced by the elements the
/// platform writes back for it. `changed` is set when a list differs from the
/// one the document holds.
fn project_handler_list(
    node: &XmlElement,
    list: HandlerList,
    rules: FormHandlerListRules,
    changed: &mut bool,
) -> Option<Vec<XmlNode>> {
    let mut handlers = Vec::new();
    for (index, child) in node.children().iter().enumerate() {
        let XmlNode::Element(element) = child else {
            continue;
        };
        if element.name().raw() != list.tag() {
            continue;
        }
        let Some(handler) = source_handler(element, list) else {
            // A record this rule does not know leaves its whole list alone.
            return Some(node.children().to_vec());
        };
        handlers.push((index, handler));
    }
    if handlers.is_empty() {
        return Some(node.children().to_vec());
    }
    let Some(groups) = group_handlers(node.children(), handlers, list) else {
        return Some(node.children().to_vec());
    };
    // The elements the platform writes back, per group that differs from the
    // document, with the child range it replaces.
    let mut replacements = Vec::new();
    for group in &groups {
        let original: Vec<_> = group.handlers.iter().map(SourceHandler::binding).collect();
        let slots = match list {
            HandlerList::Command if rules.one_slot_commands => {
                FormHandlerSlots::from_last_action(original)
            }
            HandlerList::Command => FormHandlerSlots::from_command_actions(original),
            HandlerList::Events => FormHandlerSlots::from_event_actions(original),
        };
        let exported = slots.exported_actions(rules.spell_call_types);
        let held: Vec<_> = group.handlers.iter().map(SourceHandler::binding).collect();
        if exported == held {
            continue;
        }
        *changed = true;
        let mut elements = Vec::with_capacity(exported.len());
        for binding in exported {
            elements.push(handler_element(list, group.name, binding)?);
        }
        replacements.push((group.start, group.end, elements));
    }
    if replacements.is_empty() {
        return Some(node.children().to_vec());
    }
    // The whitespace between two elements of a group separates the elements
    // written in its place, so the list keeps its indentation.
    let mut children = Vec::with_capacity(node.children().len());
    let mut index = 0;
    while index < node.children().len() {
        let Some(replacement) = replacements
            .iter()
            .find(|replacement| replacement.0 == index)
        else {
            children.push(node.children()[index].clone());
            index += 1;
            continue;
        };
        let (start, end, elements) = replacement;
        let separator = groups
            .iter()
            .find(|group| group.start == *start)
            .and_then(|group| group.positions.get(1))
            .and_then(|second| second.checked_sub(1))
            .map(|at| &node.children()[at])
            .filter(|node| blank(node))
            .cloned();
        for (at, element) in elements.iter().enumerate() {
            if at > 0
                && let Some(separator) = separator.as_ref()
            {
                children.push(separator.clone());
            }
            children.push(element.clone());
        }
        index = *end + 1;
    }
    Some(children)
}

/// The handler elements of one list split into the groups the rule resolves:
/// a command's actions are one group, an event's are one group per name in the
/// order the names first appear. `None` when another element stands between
/// the elements of a group, so the list is not one this rule rewrites in
/// place.
fn group_handlers<'a>(
    children: &[XmlNode],
    handlers: Vec<(usize, SourceHandler<'a>)>,
    list: HandlerList,
) -> Option<Vec<HandlerGroup<'a>>> {
    let mut groups: Vec<HandlerGroup<'a>> = Vec::new();
    for (index, handler) in handlers {
        let group = match list {
            HandlerList::Command => groups.first_mut(),
            HandlerList::Events => groups.iter_mut().find(|group| group.name == handler.name),
        };
        match group {
            Some(group) => {
                group.end = index;
                group.positions.push(index);
                group.handlers.push(handler);
            }
            None => groups.push(HandlerGroup {
                name: handler.name,
                start: index,
                end: index,
                positions: vec![index],
                handlers: vec![handler],
            }),
        }
    }
    let consecutive = groups.iter().all(|group| {
        (group.start..=group.end)
            .filter(|at| matches!(children[*at], XmlNode::Element(_)))
            .all(|at| group.positions.contains(&at))
    });
    consecutive.then_some(groups)
}

/// The element the platform writes back for one handler of a list.
fn handler_element(
    list: HandlerList,
    name: &str,
    (call_type, handler): (Option<FormCommandActionCallType>, &str),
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
