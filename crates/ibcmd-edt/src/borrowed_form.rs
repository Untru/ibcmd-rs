//! Transport of a separately serialized EDT base-form snapshot.
use crate::{
    EdtError,
    borrowed_languages::{attribute, child, namespace, replace_child, serialize},
};
use formats_xml::form::{FormDialect, prepare_form_presence, read_form};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, QName, XmlElement, XmlNode, XmlReader, XmlText};
use morph1c_core::{
    ir::{FormBody, Uuid},
    version::{FormatVersion, with_source_version},
};
use std::{fs, path::Path};

const LOGFORM: &str = "http://v8.1c.ru/8.3/xcf/logform";

pub(crate) fn read(path: &Path, version: FormatVersion) -> Result<FormBody, EdtError> {
    let bytes = fs::read(path).map_err(EdtError::source)?;
    with_source_version(Some(version), || read_form(FormDialect::Edt, &bytes))
        .map_err(|error| EdtError::new(format!("cannot read adopted BaseForm: {error}")))
}

pub(crate) fn attach(
    path: &Path,
    base_form: &FormBody,
    object: ObjectUuid,
    version: FormatVersion,
) -> Result<(), EdtError> {
    let form_bytes = fs::read(path).map_err(EdtError::source)?;
    let current = XmlReader::from_slice(&form_bytes).map_err(EdtError::source)?;
    let mut typed = base_form.clone();
    // An inherited EDT snapshot omits the separately authored command
    // interface. Native BaseForm makes it implicit when the auto bar exists.
    if typed.auto_command_bar.is_some() && !typed.command_interface {
        typed.command_interface = true;
    }
    let projected = prepare_form_presence(
        &typed,
        Uuid(*object.as_bytes()),
        FormDialect::Designer,
        version,
        None,
    )
    .map_err(|error| EdtError::new(format!("cannot project adopted BaseForm: {error}")))?;
    if projected.resource.is_some()
        || projected.chart_resource.is_some()
        || projected.event_resource.is_some()
        || projected.picture_resource.is_some()
        || !projected.assets.is_empty()
    {
        return Err(EdtError::new(
            "adopted BaseForm requires unsupported standalone companion data",
        ));
    }
    let base = XmlReader::from_slice(&projected.bytes).map_err(EdtError::source)?;
    let (current_root, base_root) = (current.root(), base.root());
    if [current_root, base_root].into_iter().any(|root| {
        root.name().local() != "Form" || namespace(&[root], root.name().prefix()) != Some(LOGFORM)
    }) || child(current_root, "BaseForm")?.is_some()
        || attribute(current_root, "version") != attribute(base_root, "version")
    {
        return Err(EdtError::new(
            "incompatible generated adopted form envelopes",
        ));
    }
    for attr in base_root.attributes() {
        if let AttributeKind::Namespace(prefix) = attr.kind()
            && namespace(&[current_root], prefix.as_deref()) != Some(attr.value())
        {
            return Err(EdtError::new(
                "adopted BaseForm namespace differs from the current form",
            ));
        }
    }
    let mut current_root = current_root.clone();
    if let Some(events) = child(&current_root, "Events")? {
        let mut nodes = Vec::with_capacity(events.children().len());
        for node in events.children() {
            let XmlNode::Element(event) = node else {
                nodes.push(node.clone());
                continue;
            };
            if event.name().raw() != "Event" || attribute(event, "name") != Some("OnCreateAtServer")
            {
                return Err(EdtError::new(
                    "unsupported event binding in adopted common form",
                ));
            }
            if attribute(event, "callType").is_some() {
                return Err(EdtError::new("unexpected generated adopted form call type"));
            }
            if child(base_root, "Events")?.is_some_and(|base_events| {
                base_events.children().iter().any(|node| {
                    matches!(node, XmlNode::Element(base_event)
                        if attribute(base_event, "name") == attribute(event, "name"))
                })
            }) {
                return Err(EdtError::new(
                    "unsupported inherited root event binding in adopted common form",
                ));
            }

            // An EDT root OnCreateAtServer handler on an adopted common
            // form is emitted with the native default Before binding.
            let item =
                XmlReader::from_slice(b"<Event callType=\"Before\"/>").map_err(EdtError::source)?;
            let mut attrs = event.attributes().to_vec();
            attrs.extend_from_slice(item.root().attributes());
            nodes.push(XmlNode::Element(XmlElement::with_parts(
                event.name().clone(),
                attrs,
                event.children().to_vec(),
            )));
        }
        current_root = replace_child(&current_root, events.with_children(nodes));
    }
    if current_root.children().iter().any(|node| {
        matches!(node, XmlNode::Element(element) if element.name().local() != "Events" && has_call_bindings(element))
    }) {
        return Err(EdtError::new("unsupported nested event or command binding in adopted common form"));
    }

    let version_attr = base_root
        .attributes()
        .iter()
        .find(
            |attr| matches!(attr.kind(), AttributeKind::Ordinary(name) if name.raw() == "version"),
        )
        .ok_or_else(|| EdtError::new("generated BaseForm has no version"))?;
    let base_node = XmlElement::with_parts(
        QName::new("BaseForm").map_err(EdtError::source)?,
        vec![version_attr.clone()],
        indent_children(base_root),
    );
    let mut children = current_root.children().to_vec();
    if matches!(children.last(), Some(XmlNode::Text(text)) if text.value().trim().is_empty()) {
        children.pop();
    }
    children.push(XmlNode::Text(XmlText::new("\r\n\t")));
    children.push(XmlNode::Element(base_node));
    children.push(XmlNode::Text(XmlText::new("\r\n")));
    let document = current.with_root(current_root.with_children(children));
    fs::write(path, serialize(&document)?).map_err(EdtError::source)
}

fn has_call_bindings(node: &XmlElement) -> bool {
    matches!(node.name().raw(), "Event" | "Action")
        || node
            .children()
            .iter()
            .any(|child| matches!(child, XmlNode::Element(child) if has_call_bindings(child)))
}

fn indent_children(node: &XmlElement) -> Vec<XmlNode> {
    let has_elements = node
        .children()
        .iter()
        .any(|child| matches!(child, XmlNode::Element(_)));
    node.children()
        .iter()
        .map(|child| match child {
            XmlNode::Element(element) => {
                XmlNode::Element(element.with_children(indent_children(element)))
            }
            XmlNode::Text(text) if has_elements && text.value().trim().is_empty() => {
                XmlNode::Text(XmlText::new(text.value().replace('\n', "\n\t")))
            }
            _ => child.clone(),
        })
        .collect()
}
