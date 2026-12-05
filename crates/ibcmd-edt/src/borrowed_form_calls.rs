//! Preserve call modes around the ordinary EDT/Designer form codecs.
use crate::{
    EdtError,
    borrowed_languages::{
        attribute, child, leaf_text, namespace, remove_child, replace_child, required_text,
        serialize, value,
    },
};
use ibcmd_xml::{AttributeKind, QName, XmlElement, XmlNode, XmlReader, XmlText};
use std::collections::BTreeMap;

const FORM: &str = "http://g5.1c.ru/v8/dt/form";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

#[derive(Default)]
pub(crate) struct Calls {
    bindings: BTreeMap<(String, String), CallBinding>,
    additional_events: BTreeMap<(Option<String>, String, String), String>,
    typed: bool,
}

struct CallBinding {
    mode: String,
    count: usize,
}

impl Calls {
    pub(crate) fn prepare(bytes: &[u8]) -> Result<(Vec<u8>, Self), EdtError> {
        Self::prepare_form(bytes, false)
    }

    pub(crate) fn prepare_base(bytes: &[u8]) -> Result<Vec<u8>, EdtError> {
        Self::prepare_form(bytes, true).map(|(bytes, _)| bytes)
    }

    pub(crate) fn is_typed(&self) -> bool {
        self.typed
    }

    fn prepare_form(bytes: &[u8], base: bool) -> Result<(Vec<u8>, Self), EdtError> {
        let doc = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
        let mut calls = Self::default();
        let root = doc.root();
        let normalized = calls.prepare_element(root, &[root], base)?;
        let normalized = calls.stage_events(root, &normalized, &[root], None)?;
        Ok((serialize(&doc.with_root(normalized))?, calls))
    }

    fn insert(&mut self, event: String, method: String, mode: String) -> Result<(), EdtError> {
        if !matches!(
            mode.as_str(),
            "Before" | "After" | "ChangeAndValidate" | "Override"
        ) {
            return Err(EdtError::new(format!(
                "unsupported adopted form call type {mode}"
            )));
        }
        let entry = self
            .bindings
            .entry((event, method))
            .or_insert_with(|| CallBinding {
                mode: mode.clone(),
                count: 0,
            });
        if entry.mode != mode {
            return Err(EdtError::new(
                "ambiguous adopted form call type for a repeated handler",
            ));
        }
        entry.count += 1;
        Ok(())
    }

    fn stage_events(
        &mut self,
        source: &XmlElement,
        normalized: &XmlElement,
        scope: &[&XmlElement],
        owner: Option<&XmlElement>,
    ) -> Result<XmlElement, EdtError> {
        // The ordinary codec accepts one handler per event. Keep the first
        // handler as its anchor and restore the remaining extension calls
        // beside it when the Designer Events list is available.
        let mut first = BTreeMap::<String, (String, Option<String>)>::new();
        let mut nodes = Vec::with_capacity(normalized.children().len());
        for (raw, staged) in source.children().iter().zip(normalized.children()) {
            if let XmlNode::Element(handler) = raw
                && handler.name().raw() == "handlers"
                && child(handler, "event")?.is_some()
            {
                let event = required_text(handler, "event")?;
                let method = required_text(handler, "name")?;
                if method.trim().is_empty() {
                    return Err(EdtError::new("adopted event handler name is empty"));
                }
                let mut handler_scope = scope.to_vec();
                handler_scope.push(handler);
                let typed = schema_type(handler, &handler_scope)? == Some("EventHandlerExtension");
                let mode = child(handler, "callType")?
                    .map(leaf_text)
                    .transpose()?
                    .unwrap_or_else(|| "Before".to_owned());
                if let Some((anchor, first_mode)) = first.get_mut(&event) {
                    if !typed
                        || mode != "After"
                        || !matches!(
                            first_mode.take().as_deref(),
                            Some("Before" | "Override" | "ChangeAndValidate")
                        )
                    {
                        return Err(EdtError::new("unsupported repeated adopted event"));
                    }
                    let owner_id = owner
                        .map(|field| -> Result<String, EdtError> {
                            let id = required_text(field, "id")?
                                .parse::<i32>()
                                .map_err(EdtError::source)?;
                            Ok(id.to_string())
                        })
                        .transpose()?;
                    if self
                        .additional_events
                        .insert((owner_id, event, anchor.clone()), method)
                        .is_some()
                    {
                        return Err(EdtError::new("ambiguous adopted event owner"));
                    }
                    continue;
                }
                first.insert(event, (method, typed.then_some(mode)));
            }
            nodes.push(staged.clone());
        }
        Ok(normalized.with_children(nodes))
    }

    fn prepare_element(
        &mut self,
        element: &XmlElement,
        scope: &[&XmlElement],
        base: bool,
    ) -> Result<XmlElement, EdtError> {
        let mut namespaces = scope.to_vec();
        namespaces.push(element);
        if element.name().raw() == "handlers" && child(element, "event")?.is_some() {
            let mode = child(element, "callType")?.map(leaf_text).transpose()?;
            let type_id = schema_type(element, &namespaces)?;
            match type_id {
                Some("EventHandlerExtension") if !base => {
                    validate_children(element, &namespaces, &["event", "name", "callType"])?;
                    validate_type_only(element, &namespaces)?;
                    let mode = mode.unwrap_or_else(|| "Before".to_owned());
                    let event = required_text(element, "event")?;
                    let name = required_text(element, "name")?;
                    self.insert(event, name, mode)?;
                    self.typed = true;
                    let handlers = remove_child(element, "callType");
                    return Ok(without_type(&handlers, &namespaces));
                }
                None if mode.is_none() => {
                    self.insert(
                        required_text(element, "event")?,
                        required_text(element, "name")?,
                        "Before".to_owned(),
                    )?;
                }
                _ => return Err(EdtError::new("unsupported adopted form event type")),
            }
        }
        if element.name().raw() == "action"
            && let Some(kind) = schema_type(element, &namespaces)?
        {
            match kind {
                "FormExtensionCommandHandlerContainer" => {
                    let handlers = child(element, "handlers")?
                        .ok_or_else(|| EdtError::new("adopted command is missing its handler"))?;
                    validate_children(element, &namespaces, &["handlers"])?;
                    validate_type_only(element, &namespaces)?;
                    if handlers.attributes().iter().any(|attr| {
                        !matches!(attr.kind(),
                        AttributeKind::Namespace(None) if attr.value().is_empty())
                    }) {
                        return Err(EdtError::new(
                            "unexpected adopted command handler attributes",
                        ));
                    }
                    let mut handler_scope = namespaces.clone();
                    handler_scope.push(handlers);
                    validate_children(handlers, &handler_scope, &["name", "callType"])?;
                    let name = required_text(handlers, "name")?;
                    let mode = child(handlers, "callType")?
                        .map(leaf_text)
                        .transpose()?
                        .unwrap_or_else(|| "Before".to_owned());
                    // A deeper inherited snapshot carries a previous
                    // ChangeAndValidate command as an ordinary Action.
                    if base && mode != "ChangeAndValidate" {
                        return Err(EdtError::new("unsupported extension call type in BaseForm"));
                    }
                    self.insert(String::new(), name.clone(), mode)?;
                    self.typed = true;
                    let mut normalized = without_type(element, &namespaces);
                    let reference = XmlReader::from_slice(br#"<action xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="form:FormCommandHandlerContainer"/>"#)
                        .map_err(EdtError::source)?;
                    let mut attrs = normalized.attributes().to_vec();
                    attrs.extend(
                        reference
                            .root()
                            .attributes()
                            .iter()
                            .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)))
                            .cloned(),
                    );
                    let handler = XmlElement::new(QName::new("handler").map_err(EdtError::source)?)
                        .with_children(vec![XmlNode::Element(value("name", &name)?)]);
                    normalized = XmlElement::with_parts(
                        normalized.name().clone(),
                        attrs,
                        vec![XmlNode::Element(handler)],
                    );
                    return Ok(normalized);
                }
                "FormCommandHandlerContainer" => {
                    let handler = child(element, "handler")?
                        .ok_or_else(|| EdtError::new("command action lacks its handler"))?;
                    self.insert(
                        String::new(),
                        required_text(handler, "name")?,
                        "Before".to_owned(),
                    )?;
                }
                _ => {}
            }
        }
        let mut nodes = Vec::with_capacity(element.children().len());
        for node in element.children() {
            nodes.push(match node {
                XmlNode::Element(child) => {
                    XmlNode::Element(self.prepare_element(child, &namespaces, base)?)
                }
                other => other.clone(),
            });
        }
        let normalized = element.with_children(nodes);
        if element.name().raw() == "items"
            && child(element, "type")?
                .map(leaf_text)
                .transpose()?
                .as_deref()
                == Some("CheckBoxField")
            && schema_type(element, &namespaces)? == Some("FormField")
        {
            return self.stage_events(element, &normalized, &namespaces, Some(element));
        }
        Ok(normalized)
    }

    pub(crate) fn restore(&self, root: &XmlElement) -> Result<XmlElement, EdtError> {
        let mut counts = BTreeMap::new();
        let result = self.restore_element(root, &mut counts)?;
        if self
            .bindings
            .iter()
            .any(|(key, binding)| counts.get(key) != Some(&binding.count))
        {
            return Err(EdtError::new(
                "generated form did not preserve the adopted handler roster",
            ));
        }
        Ok(result)
    }

    fn restore_events(
        &self,
        owner: &XmlElement,
        owner_id: Option<&str>,
    ) -> Result<Option<XmlElement>, EdtError> {
        let Some(events) = child(owner, "Events")? else {
            return Ok(None);
        };
        let mut nodes = Vec::new();
        for node in events.children() {
            let indent = nodes
                .last()
                .filter(
                    |node| matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()),
                )
                .cloned();
            nodes.push(node.clone());
            if let XmlNode::Element(event) = node
                && event.name().raw() == "Event"
                && let Some(name) = attribute(event, "name")
                && let Some(method) = self.additional_events.get(&(
                    owner_id.map(str::to_owned),
                    name.to_owned(),
                    handler_text(event),
                ))
            {
                nodes.extend(indent);
                nodes.push(XmlNode::Element(
                    event.with_children(vec![XmlNode::Text(XmlText::new(method))]),
                ));
            }
        }
        Ok(Some(replace_child(owner, events.with_children(nodes))))
    }

    fn restore_element(
        &self,
        element: &XmlElement,
        counts: &mut BTreeMap<(String, String), usize>,
    ) -> Result<XmlElement, EdtError> {
        let owner_id = match element.name().raw() {
            "Form" => Some(None),
            "CheckBoxField" => attribute(element, "id").map(Some),
            _ => None,
        };
        let restored = if let Some(id) = owner_id
            && !self.additional_events.is_empty()
        {
            self.restore_events(element, id)?
        } else {
            None
        };
        let element = restored.as_ref().unwrap_or(element);
        let event_name = match element.name().raw() {
            "Event" => attribute(element, "name"),
            "Action" => Some(""),
            _ => None,
        };
        if let Some(name) = event_name {
            if attribute(element, "callType").is_some() {
                return Err(EdtError::new(
                    "ordinary form unexpectedly has a handler call type",
                ));
            }
            if element
                .children()
                .iter()
                .all(|node| matches!(node, XmlNode::Text(_)))
            {
                let handler = handler_text(element);
                let key = (name.to_owned(), handler);
                if let Some(binding) = self.bindings.get(&key) {
                    *counts.entry(key).or_default() += 1;
                    let source = format!("<Event callType=\"{}\"/>", binding.mode);
                    let format =
                        XmlReader::from_slice(source.as_bytes()).map_err(EdtError::source)?;
                    let mut attrs = element.attributes().to_vec();
                    attrs.extend_from_slice(format.root().attributes());
                    return Ok(XmlElement::with_parts(
                        element.name().clone(),
                        attrs,
                        element.children().to_vec(),
                    ));
                }
            }
        }
        let mut nodes = Vec::with_capacity(element.children().len());
        for node in element.children() {
            nodes.push(match node {
                XmlNode::Element(child) => XmlNode::Element(self.restore_element(child, counts)?),
                other => other.clone(),
            });
        }
        Ok(element.with_children(nodes))
    }
}

fn handler_text(element: &XmlElement) -> String {
    element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Text(text) => Some(text.value()),
            _ => None,
        })
        .collect()
}

fn schema_type<'a>(
    element: &'a XmlElement,
    scope: &[&XmlElement],
) -> Result<Option<&'a str>, EdtError> {
    let typed = element
        .attributes()
        .iter()
        .find_map(|attr| match attr.kind() {
            AttributeKind::Ordinary(name)
                if name.local() == "type" && namespace(scope, name.prefix()) == Some(XSI) =>
            {
                Some(attr.value())
            }
            _ => None,
        });
    let Some(typed) = typed else { return Ok(None) };
    let ty = typed
        .split_once(':')
        .filter(|(prefix, _)| namespace(scope, Some(prefix)) == Some(FORM))
        .map(|(_, ty)| ty)
        .ok_or_else(|| EdtError::new("invalid namespace on adopted form handler"))?;
    Ok(Some(ty))
}

fn without_type(element: &XmlElement, scope: &[&XmlElement]) -> XmlElement {
    let attrs = element.attributes().iter().filter(|attr| !matches!(attr.kind(),
        AttributeKind::Ordinary(name) if name.local()=="type" && namespace(scope, name.prefix())==Some(XSI))).cloned().collect();
    XmlElement::with_parts(element.name().clone(), attrs, element.children().to_vec())
}

fn validate_children(
    parent: &XmlElement,
    scope: &[&XmlElement],
    allowed: &[&str],
) -> Result<(), EdtError> {
    for item in parent.children() {
        if let Some(element) = crate::borrowed_children::field(item)? {
            crate::borrowed_languages::require_unqualified_element(scope, element)?;
            if !allowed.contains(&element.name().raw()) {
                return Err(EdtError::new("unexpected adopted form handler content"));
            }
        }
    }
    Ok(())
}

fn validate_type_only(element: &XmlElement, scope: &[&XmlElement]) -> Result<(), EdtError> {
    if element.attributes().iter().any(|attr| matches!(attr.kind(),
        AttributeKind::Ordinary(name) if name.local() != "type" || namespace(scope, name.prefix()) != Some(XSI)))
    {
        return Err(EdtError::new("unexpected adopted form handler container attributes"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_checkbox_events_stay_with_their_control_id() {
        let source =
            include_bytes!("../tests/fixtures/extension-adoption/checkbox-interceptors.form");
        let (normalized, calls) = Calls::prepare(source).unwrap();
        let normalized = std::str::from_utf8(&normalized).unwrap();
        assert_eq!(normalized.matches("<event>OnChange</event>").count(), 2);
        assert!(
            !normalized.contains("ProbeFirstAfter") && !normalized.contains("ProbeSecondAfter")
        );
        let designer = XmlReader::from_slice(br#"<Form><ChildItems>
            <CheckBoxField name="SecondFlag" id="10"><Events><Event name="OnChange">ProbeValidate</Event></Events></CheckBoxField>
            <CheckBoxField name="FirstFlag" id="4"><Events><Event name="OnChange">ProbeValidate</Event></Events></CheckBoxField>
            </ChildItems></Form>"#).unwrap();
        let output = calls.restore(designer.root()).unwrap();
        let output = serialize(&designer.with_root(output)).unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        let (second, first) = output.split_once("name=\"FirstFlag\"").unwrap();
        assert!(second.contains(r#"callType="After">ProbeSecondAfter</Event>"#));
        assert!(first.contains(r#"callType="After">ProbeFirstAfter</Event>"#));
        assert_eq!(output.matches("callType=\"ChangeAndValidate\"").count(), 2);
    }

    fn body(child: &str) -> String {
        format!(r#"<form:Form xmlns:form="{FORM}" xmlns:xsi="{XSI}">{child}</form:Form>"#)
    }

    #[test]
    fn rejects_base_event_interceptors_without_a_native_base_projection() {
        let src = body(
            r#"<handlers xsi:type="form:EventHandlerExtension"><event>OnChange</event>
            <name>Probe</name><callType>After</callType></handlers>"#,
        );
        assert!(Calls::prepare_base(src.as_bytes()).is_err());
    }

    #[test]
    fn rejects_foreign_or_annotated_extension_command_wrappers() {
        for attrs in [r#"xmlns="urn:foreign""#, r#"unrecognized="yes""#] {
            let src = body(&format!(
                r#"<commands><action xsi:type="form:FormExtensionCommandHandlerContainer">
                <handlers {attrs}><name>Probe</name><callType>After</callType></handlers>
                </action></commands>"#
            ));
            assert!(Calls::prepare(src.as_bytes()).is_err());
        }
    }

    #[test]
    fn retains_witnessed_nested_command_handler() {
        let src = body(
            r#"<commands><action xsi:type="form:FormExtensionCommandHandlerContainer">
            <handlers><name>Probe</name><callType>ChangeAndValidate</callType></handlers>
            </action></commands>"#,
        );
        let (ordinary, calls) = Calls::prepare(src.as_bytes()).unwrap();
        assert!(
            std::str::from_utf8(&ordinary)
                .unwrap()
                .contains("FormCommandHandlerContainer")
        );
        let doc = XmlReader::from_slice(
            b"<Form><Commands><Command><Action>Probe</Action></Command></Commands></Form>",
        )
        .unwrap();
        let rewritten = doc.with_root(calls.restore(doc.root()).unwrap());
        assert!(
            std::str::from_utf8(&serialize(&rewritten).unwrap())
                .unwrap()
                .contains(r#"<Action callType="ChangeAndValidate">Probe</Action>"#)
        );
        assert!(Calls::prepare_base(src.as_bytes()).is_ok());
    }
}
