//! Transport of a separately serialized EDT base-form snapshot.
use crate::borrowed_form_calls::Calls;
use crate::{
    EdtError,
    borrowed_languages::{attribute, child, leaf_text, namespace, replace_child, serialize},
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
const EDT_FORM: &str = "http://g5.1c.ru/v8/dt/form";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// Some EDT versions explicitly write false in the same roleless FormField
/// visibility that the ordinary codec represents as an empty collection.
pub(crate) fn normalize_explicit_field_visibility(
    bytes: &[u8],
) -> Result<Option<Vec<u8>>, EdtError> {
    if !bytes
        .windows(b"userVisible".len())
        .any(|word| word == b"userVisible")
        || !bytes
            .windows(b">false<".len())
            .any(|word| word == b">false<")
    {
        return Ok(None);
    }
    let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
    let root = document.root();
    if root.name().local() != "Form" || namespace(&[root], root.name().prefix()) != Some(EDT_FORM) {
        return Ok(None);
    }
    let mut changed = false;
    let root = normalize_form_item(root, &mut Vec::new(), &mut changed)?;
    changed
        .then(|| serialize(&document.with_root(root)))
        .transpose()
}

fn normalize_form_item<'a>(
    element: &'a XmlElement,
    scope: &mut Vec<&'a XmlElement>,
    changed: &mut bool,
) -> Result<XmlElement, EdtError> {
    scope.push(element);
    let is_field = element.name().raw() == "items"
        && namespace(scope, None).is_none_or(str::is_empty)
        && element.attributes().iter().any(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if name.local() == "type" && namespace(scope, name.prefix()) == Some(XSI))
                && attr.value().split_once(':').is_some_and(|(prefix, class)| {
                    class == "FormField" && namespace(scope, Some(prefix)) == Some(EDT_FORM)
                })
        });
    let override_visibility = if is_field {
        child(element, "userVisible")?
            .filter(|visibility| roleless_false(scope, visibility))
            .map(|visibility| visibility.with_children(Vec::new()))
    } else {
        None
    };
    let mut nodes = Vec::with_capacity(element.children().len());
    for node in element.children() {
        nodes.push(match node {
            XmlNode::Element(child) => {
                XmlNode::Element(normalize_form_item(child, scope, changed)?)
            }
            other => other.clone(),
        });
    }
    scope.pop();
    let result = element.with_children(nodes);
    if let Some(visibility) = override_visibility {
        *changed = true;
        return Ok(replace_child(&result, visibility));
    }
    Ok(result)
}

fn roleless_false(scope: &[&XmlElement], visibility: &XmlElement) -> bool {
    if !visibility.attributes().is_empty()
        || namespace(scope, None).is_some_and(|ns| !ns.is_empty())
    {
        return false;
    }
    let mut children = visibility
        .children()
        .iter()
        .filter(|node| !matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()));
    matches!(children.next(), Some(XmlNode::Element(common))
        if common.name().raw() == "common"
            && common.attributes().is_empty()
            && leaf_text(common).is_ok_and(|value| value == "false"))
        && children.next().is_none()
}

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
    compose(path, Some(base_form), object, version, None)
}

pub(crate) fn attach_nested(
    path: &Path,
    base_form: Option<&FormBody>,
    object: ObjectUuid,
    version: FormatVersion,
    calls: &Calls,
) -> Result<(), EdtError> {
    compose(path, base_form, object, version, Some(calls))
}

fn compose(
    path: &Path,
    base_form: Option<&FormBody>,
    object: ObjectUuid,
    version: FormatVersion,
    calls: Option<&Calls>,
) -> Result<(), EdtError> {
    let form_bytes = fs::read(path).map_err(EdtError::source)?;
    let current = XmlReader::from_slice(&form_bytes).map_err(EdtError::source)?;
    let Some(base_form) = base_form else {
        let calls = calls.ok_or_else(|| EdtError::new("missing adopted BaseForm"))?;
        let updated = current.with_root(calls.restore(current.root())?);
        return fs::write(path, serialize(&updated)?).map_err(EdtError::source);
    };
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
    {
        return Err(EdtError::new(
            "adopted BaseForm requires unsupported standalone companion data",
        ));
    }
    if !projected.assets.is_empty() {
        let directory = path
            .parent()
            .ok_or_else(|| EdtError::new("missing form output directory"))?;
        for (relative, expected) in &projected.assets {
            ibcmd_xml::source_tree::SourcePath::new(relative).map_err(EdtError::source)?;
            let shared = directory.join(relative);
            if fs::read(&shared).map_err(EdtError::source)? != *expected {
                return Err(EdtError::new(
                    "BaseForm picture differs from the current picture asset",
                ));
            }
        }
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
    let current_root = if let Some(calls) = calls {
        calls.restore(current_root)?
    } else {
        legacy_calls(current_root, base_root)?
    };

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

fn legacy_calls(current_root: &XmlElement, base_root: &XmlElement) -> Result<XmlElement, EdtError> {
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

    Ok(current_root)
}

#[cfg(test)]
mod visibility_tests {
    use super::*;

    #[test]
    fn normalizes_only_the_explicit_roleless_field_flag() {
        let source =
            include_bytes!("../tests/fixtures/extension-adoption/explicit-field-visibility.form");
        let output = normalize_explicit_field_visibility(source)
            .unwrap()
            .unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        let document = XmlReader::from_slice(output.as_bytes()).unwrap();
        let first_field = document
            .root()
            .children()
            .iter()
            .find_map(|node| match node {
                XmlNode::Element(element) => Some(element),
                _ => None,
            })
            .unwrap();
        assert!(
            child(first_field, "userVisible")
                .unwrap()
                .unwrap()
                .children()
                .is_empty()
        );
        assert_eq!(output.matches("<common>false</common>").count(), 1);
        assert!(output.contains("<role>Role.ProbeRole</role>"));
        assert!(
            normalize_explicit_field_visibility(output.as_bytes())
                .unwrap()
                .is_none()
        );
    }
}
