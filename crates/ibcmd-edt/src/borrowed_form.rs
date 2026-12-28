//! Transport of a separately serialized EDT base-form snapshot.
use crate::borrowed_form_calls::Calls;
use crate::{
    EdtError,
    borrowed_languages::{
        attribute, child, leaf_text, namespace, remove_child, replace_child, serialize, value,
    },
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

pub(crate) fn normalize_edt_form(bytes: &[u8]) -> Result<Option<Vec<u8>>, EdtError> {
    let contains = |token: &[u8]| bytes.windows(token.len()).any(|word| word == token);
    let explicit_visibility = contains(b"userVisible") && contains(b">false<");
    let catalog_handler = contains(b"CatalogFormExtInfo");
    let start_choice = contains(b"StartChoice") && contains(b"InputFieldExtInfo");
    let auto_fill = contains(b"autoCommandBar") && contains(b"<autoFill>false</autoFill>");
    let comments = contains(b"<!--");
    let attributes = contains(b"<attributes") || contains(b"<columns>");
    let dynamic_table = contains(b"DynamicListTableExtInfo") || contains(b"DynamicListExtInfo");
    if !explicit_visibility
        && !catalog_handler
        && !start_choice
        && !auto_fill
        && !comments
        && !attributes
        && !dynamic_table
    {
        return Ok(None);
    }
    let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
    let root = document.root();
    if root.name().local() != "Form" || namespace(&[root], root.name().prefix()) != Some(EDT_FORM) {
        return Ok(None);
    }
    let mut changed = false;
    let root = if explicit_visibility || attributes || dynamic_table || start_choice {
        normalize_form_item(root, &mut Vec::new(), &mut changed)?
    } else {
        root.clone()
    };
    let root = if catalog_handler {
        let form = move_create_handler(&root, &mut changed)?;
        move_extension_handlers(
            &form,
            &[&form],
            "CatalogFormExtInfo",
            &[
                "BeforeWriteAtServer",
                "AfterWriteAtServer",
                "OnReadAtServer",
            ],
            &mut changed,
        )?
    } else {
        root
    };
    let root = if auto_fill {
        normalize_auto_fill(&root, &mut changed)?
    } else {
        root
    };
    let prolog = document.before_root();
    let prolog_comments = if prolog.iter().all(|node| match node {
        XmlNode::Comment(_) => true,
        XmlNode::Text(text) => text.value().trim().is_empty(),
        _ => false,
    }) {
        prolog
            .iter()
            .filter(|node| matches!(node, XmlNode::Comment(_)))
            .count()
    } else {
        0
    };
    if !changed && prolog_comments == 0 {
        return Ok(None);
    }
    let mut bytes = serialize(&document.with_root(root))?;
    // Designer has no storage for EDT prolog comments. Only remove the
    // validated prolog comments; body content stays under the regular codec.
    for _ in 0..prolog_comments {
        let start = bytes
            .windows(4)
            .position(|word| word == b"<!--")
            .ok_or_else(|| EdtError::new("could not locate the EDT prolog comment"))?;
        let end = bytes[start + 4..]
            .windows(3)
            .position(|word| word == b"-->")
            .ok_or_else(|| EdtError::new("could not locate the EDT prolog comment end"))?;
        bytes.drain(start..start + 7 + end);
    }
    Ok(Some(bytes))
}

fn normalize_auto_fill(form: &XmlElement, changed: &mut bool) -> Result<XmlElement, EdtError> {
    let Some(bar) = child(form, "autoCommandBar")? else {
        return Ok(form.clone());
    };
    if namespace(&[form, bar], None).is_none_or(str::is_empty)
        && let Some(flag) = child(bar, "autoFill")?
        && flag.attributes().is_empty()
        && leaf_text(flag)? == "false"
    {
        // Absent is false in the EDT AutoCommandBar model.
        *changed = true;
        return Ok(replace_child(form, remove_child(bar, "autoFill")));
    }
    Ok(form.clone())
}

fn has_edt_form_type(scope: &[&XmlElement], element: &XmlElement, expected: &str) -> bool {
    namespace(scope, None).is_none_or(str::is_empty)
        && element.attributes().iter().any(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if name.local() == "type" && namespace(scope, name.prefix()) == Some(XSI))
                && attr.value().split_once(':').is_some_and(|(prefix, class)| {
                    class == expected && namespace(scope, Some(prefix)) == Some(EDT_FORM)
                })
        })
}

// Some EDT sources place the common OnCreateAtServer event in catalog
// ExtInfo. Designer merges both event owners into the same Events list.
fn move_create_handler(form: &XmlElement, changed: &mut bool) -> Result<XmlElement, EdtError> {
    let Some(info) = child(form, "extInfo")?
        .filter(|info| has_edt_form_type(&[form, info], info, "CatalogFormExtInfo"))
    else {
        return Ok(form.clone());
    };
    if namespace(&[form], None).is_some_and(|ns| !ns.is_empty()) {
        return Ok(form.clone());
    }
    let mut handler = None;
    let mut remaining = Vec::with_capacity(info.children().len());
    for node in info.children() {
        if let XmlNode::Element(event) = node
            && event.name().raw() == "handlers"
            && event.attributes().is_empty()
            && child(event, "event")?
                .map(leaf_text)
                .transpose()?
                .as_deref()
                == Some("OnCreateAtServer")
        {
            if handler.replace(node.clone()).is_some() {
                return Err(EdtError::new("duplicate catalog OnCreateAtServer handler"));
            }
        } else {
            remaining.push(node.clone());
        }
    }
    let Some(handler) = handler else {
        return Ok(form.clone());
    };
    let form = replace_child(form, info.with_children(remaining));
    let mut nodes = form.children().to_vec();
    let at = nodes.iter().rposition(|node| {
        matches!(node, XmlNode::Element(element) if matches!(
            element.name().raw(),
            "title" | "items" | "commandBarLocation" | "showCommandBar" | "autoCommandBar" | "handlers"
        ))
    }).map_or(0, |index| index + 1);
    nodes.insert(at, handler);
    *changed = true;
    Ok(form.with_children(nodes))
}

// Designer has one event list. Normalize the alternate EDT placement
// only for handlers whose extension owner is known from the SDK.
fn move_extension_handlers(
    owner: &XmlElement,
    scope: &[&XmlElement],
    kind: &str,
    names: &[&str],
    changed: &mut bool,
) -> Result<XmlElement, EdtError> {
    let Some(info) = child(owner, "extInfo")? else {
        return Ok(owner.clone());
    };
    let mut frames = scope.to_vec();
    frames.push(info);
    if !has_edt_form_type(&frames, info, kind) {
        return Ok(owner.clone());
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut moved = Vec::new();
    let mut retained = Vec::new();
    for (container, local) in [(info, false), (owner, true)] {
        for node in container.children() {
            if let XmlNode::Element(handler) = node
                && handler.name().raw() == "handlers"
                && handler.attributes().is_empty()
                && let Some(name) = child(handler, "event")?.map(leaf_text).transpose()?
                && names.contains(&name.as_str())
            {
                if !seen.insert(name.clone()) {
                    let mut message = format!("duplicate {name} in {kind}/handlers");
                    if kind == "InputFieldExtInfo"
                        && let Some(field) = child(owner, "name")?
                    {
                        message.push_str(&format!(" for field {}", leaf_text(field)?));
                    }
                    return Err(EdtError::new(message));
                }
                if local {
                    moved.push(node.clone());
                    continue;
                }
            }
            if local {
                retained.push(node.clone());
            }
        }
    }
    if moved.is_empty() {
        return Ok(owner.clone());
    }
    let mut nodes = info.children().to_vec();
    nodes.extend(moved);
    *changed = true;
    Ok(replace_child(
        &owner.with_children(retained),
        info.with_children(nodes),
    ))
}

/// Some EDT versions explicitly write false in the same roleless FormField
/// visibility that the ordinary codec represents as an empty collection.
fn normalize_form_item<'a>(
    element: &'a XmlElement,
    scope: &mut Vec<&'a XmlElement>,
    changed: &mut bool,
) -> Result<XmlElement, EdtError> {
    scope.push(element);
    let is_field =
        element.name().raw() == "items" && has_edt_form_type(scope, element, "FormField");
    let override_visibility = if is_field {
        child(element, "userVisible")?
            .filter(|visibility| roleless_false(scope, visibility))
            .map(|visibility| visibility.with_children(Vec::new()))
    } else {
        None
    };
    let missing_column_access = column_uses_default_access(scope, element)?;
    let refresh_period = default_table_refresh_period(scope, element)?;
    let mut nodes = Vec::with_capacity(element.children().len());
    for node in element.children() {
        nodes.push(match node {
            XmlNode::Element(child) => {
                XmlNode::Element(normalize_form_item(child, scope, changed)?)
            }
            other => other.clone(),
        });
    }
    // Native Designer omits both unrestricted flags for ordinary EDT
    // attributes without access nodes. An explicit empty flag means denial.
    let attribute = scope.len() == 2 && element.name().raw() == "attributes";
    if attribute || missing_column_access {
        for flag in ["view", "edit"] {
            if child(element, flag)?.is_some() {
                continue;
            }
            let access = XmlElement::new(QName::new(flag).map_err(EdtError::source)?)
                .with_children(vec![XmlNode::Element(value("common", "true")?)]);
            nodes.push(XmlNode::Element(access));
            *changed = true;
        }
    }
    let mut result = element.with_children(nodes);
    if is_field {
        result = move_extension_handlers(
            &result,
            scope,
            "InputFieldExtInfo",
            &["StartChoice"],
            changed,
        )?;
    }
    // The EDT codec represents false by absence. Designer always writes
    // DynamicDataRead, including false, in a dynamic list attribute.
    if scope.len() == 3
        && scope[1].name().raw() == "attributes"
        && element.name().raw() == "extInfo"
        && has_edt_form_type(scope, element, "DynamicListExtInfo")
        && let Some(flag) = child(element, "dynamicDataRead")?
        && flag.attributes().is_empty()
        && matches!(flag.children(), [XmlNode::Text(t)] if t.value() == "false")
    {
        result = remove_child(&result, "dynamicDataRead");
        *changed = true;
    }
    scope.pop();
    if let Some(ext_info) = refresh_period {
        *changed = true;
        result = replace_child(&result, ext_info);
    }
    if let Some(visibility) = override_visibility {
        *changed = true;
        return Ok(replace_child(&result, visibility));
    }
    Ok(result)
}

fn default_table_refresh_period(
    scope: &[&XmlElement],
    element: &XmlElement,
) -> Result<Option<XmlElement>, EdtError> {
    let supported_parent = match scope {
        [_, _] => true,
        [_, group, _] => {
            group.name().raw() == "items" && has_edt_form_type(&scope[..2], group, "FormGroup")
        }
        _ => false,
    };
    if !supported_parent
        || element.name().raw() != "items"
        || !has_edt_form_type(scope, element, "Table")
    {
        return Ok(None);
    }
    let Some(info) = child(element, "extInfo")? else {
        return Ok(None);
    };
    let mut ext_scope = scope.to_vec();
    ext_scope.push(info);
    if info.attributes().len() != 1
        || !has_edt_form_type(&ext_scope, info, "DynamicListTableExtInfo")
        || !info
            .children()
            .iter()
            .all(|node| matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()))
    {
        return Ok(None);
    }
    // The native readback of this empty EDT table extension stores a zero
    // refresh period. An explicit period keeps the ordinary typed route.
    Ok(Some(info.with_children(vec![XmlNode::Element(value(
        "autoRefreshPeriod",
        "0",
    )?)])))
}

fn column_uses_default_access(
    scope: &[&XmlElement],
    element: &XmlElement,
) -> Result<bool, EdtError> {
    let [_, owner, _] = scope else {
        return Ok(false);
    };
    if element.name().raw() != "columns"
        || owner.name().raw() != "attributes"
        || !element.attributes().is_empty()
        || namespace(scope, None).is_some_and(|ns| !ns.is_empty())
        || child(element, "view")?.is_some()
        || child(element, "edit")?.is_some()
    {
        return Ok(false);
    }
    let Some(value_type) = child(owner, "valueType")? else {
        return Ok(false);
    };
    if child(value_type, "types")?
        .map(leaf_text)
        .transpose()?
        .as_deref()
        != Some("ValueTable")
    {
        return Ok(false);
    }
    // The observed ValueTable column inherits unrestricted attribute access.
    // Do not infer rights from an explicitly restricted parent.
    for flag in ["view", "edit"] {
        let Some(access) = child(owner, flag)? else {
            return Ok(false);
        };
        let flags: Vec<_> = access
            .children()
            .iter()
            .filter(|node| !matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()))
            .collect();
        if !access.attributes().is_empty()
            || !matches!(flags.as_slice(), [XmlNode::Element(value)] if value.name().raw()=="common" && value.attributes().is_empty() && leaf_text(value).is_ok_and(|text|text=="true"))
        {
            return Ok(false);
        }
    }
    Ok(true)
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
mod normalization_tests {
    use super::*;

    #[test]
    fn explicit_false_dynamic_read_matches_the_native_default() {
        let form = r#"<?xml version="1.0" encoding="UTF-8"?>
<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <attributes><name>List</name><id>1</id><valueType><types>DynamicList</types></valueType>
    <view><common>true</common></view><edit><common>true</common></edit>
    <extInfo xsi:type="form:DynamicListExtInfo"><mainTable>Catalog.Books</mainTable><dynamicDataRead>false</dynamicDataRead></extInfo>
  </attributes>
</form:Form>"#;
        for (flag, expected) in [("false", false), ("true", true)] {
            let source = form.replace("false", flag);
            let output = normalize_edt_form(source.as_bytes()).unwrap();
            let body = read_form(
                FormDialect::Edt,
                output.as_deref().unwrap_or(source.as_bytes()),
            )
            .unwrap();
            assert_eq!(
                body.data_attributes[0]
                    .dynamic_list
                    .as_ref()
                    .unwrap()
                    .dynamic_data_read,
                expected
            );
        }
        for invalid in [
            form.replace("false", "other"),
            form.replace("DynamicListExtInfo", "OtherExtInfo"),
            form.replace("dynamicDataRead>", "unknown>"),
        ] {
            assert!(normalize_edt_form(invalid.as_bytes()).unwrap().is_none());
        }
    }

    #[test]
    fn nested_dynamic_table_distinguishes_empty_and_missing_extensions() {
        let xml = format!(
            r#"<form:Form xmlns:form="{EDT_FORM}" xmlns:xsi="{XSI}"><items xsi:type="form:FormGroup">
            <items xsi:type="form:Table"><name>A</name><id>2</id><extInfo xsi:type="form:DynamicListTableExtInfo"/></items>
            <items xsi:type="form:Table"><name>B</name><id>3</id></items>
        </items></form:Form>"#
        );
        let output = normalize_edt_form(xml.as_bytes()).unwrap().unwrap();
        assert_eq!(
            String::from_utf8(output)
                .unwrap()
                .matches("<autoRefreshPeriod>0</autoRefreshPeriod>")
                .count(),
            1
        );
    }

    #[test]
    fn an_empty_dynamic_table_extension_stores_a_zero_refresh_period() {
        let source = format!(
            r#"<form:Form xmlns:form="{EDT_FORM}" xmlns:xsi="{XSI}">
                 <items xsi:type="form:Table"><name>List</name><id>1</id><extInfo xsi:type="form:DynamicListTableExtInfo"/></items>
                 <items xsi:type="form:Table"><name>OtherList</name><id>2</id><extInfo xsi:type="form:DynamicListTableExtInfo"><autoRefreshPeriod>30</autoRefreshPeriod></extInfo></items>
                 <items xsi:type="form:Table"><name>CustomList</name><id>3</id><extInfo xmlns:other="urn:custom" xsi:type="other:DynamicListTableExtInfo"/></items>
               </form:Form>"#
        );
        let output = normalize_edt_form(source.as_bytes()).unwrap().unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        assert_eq!(
            output
                .matches("<autoRefreshPeriod>0</autoRefreshPeriod>")
                .count(),
            1
        );
        assert!(output.contains("<autoRefreshPeriod>30</autoRefreshPeriod>"));
        assert!(output.contains("xsi:type=\"other:DynamicListTableExtInfo\"/>"));
        assert!(normalize_edt_form(output.as_bytes()).unwrap().is_none());
    }

    #[test]
    fn normalizes_only_the_explicit_roleless_field_flag() {
        let source =
            include_bytes!("../tests/fixtures/extension-adoption/explicit-field-visibility.form");
        let output = normalize_edt_form(source).unwrap().unwrap();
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
        assert!(normalize_edt_form(output.as_bytes()).unwrap().is_none());
    }

    #[test]
    fn catalog_and_input_handlers_keep_one_owner() {
        let source = r#"<?xml version="1.0" encoding="UTF-8"?>
<form:Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:form="http://g5.1c.ru/v8/dt/form">
  <items xsi:type="form:FormField">
    <name>Product</name><id>1</id><userVisible><common>true</common></userVisible>
    <handlers><event>OnChange</event><name>Changed</name></handlers>
    <handlers><event>StartChoice</event><name>Choose</name></handlers>
    <type>InputField</type><extInfo xsi:type="form:InputFieldExtInfo"/>
  </items>
  <handlers><event>OnOpen</event><name>Opened</name></handlers>
  <handlers><event>BeforeWriteAtServer</event><name>Validate</name></handlers>
  <handlers><event>AfterWriteAtServer</event><name>Refresh</name></handlers>
  <handlers><event>OnReadAtServer</event><name>Read</name></handlers>
  <extInfo xsi:type="form:CatalogFormExtInfo"/>
</form:Form>"#.replace('\n',"\r\n");
        let output = normalize_edt_form(source.as_bytes()).unwrap().unwrap();
        let doc = XmlReader::from_slice(&output).unwrap();
        let root = doc.root();
        let item = child(root, "items").unwrap().unwrap();
        let events = |node: &XmlElement| {
            node.children()
                .iter()
                .filter_map(|n| match n {
                    XmlNode::Element(e) if e.name().raw() == "handlers" => Some((
                        leaf_text(child(e, "event").unwrap().unwrap()).unwrap(),
                        leaf_text(child(e, "name").unwrap().unwrap()).unwrap(),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(events(root), [("OnOpen".into(), "Opened".into())]);
        assert_eq!(events(item), [("OnChange".into(), "Changed".into())]);
        assert_eq!(
            events(child(item, "extInfo").unwrap().unwrap()),
            [("StartChoice".into(), "Choose".into())]
        );
        assert_eq!(
            events(child(root, "extInfo").unwrap().unwrap()),
            [
                ("BeforeWriteAtServer".into(), "Validate".into()),
                ("AfterWriteAtServer".into(), "Refresh".into()),
                ("OnReadAtServer".into(), "Read".into())
            ]
        );
        read_form(FormDialect::Edt, &output).unwrap();
        assert!(normalize_edt_form(&output).unwrap().is_none());
        for (owner, event) in [
            ("CatalogFormExtInfo", "AfterWriteAtServer"),
            ("InputFieldExtInfo", "StartChoice"),
        ] {
            let token = format!(r#"{owner}"/>"#);
            let bad=source.replace(&token,&format!(r#"{owner}"><handlers><event>{event}</event><name>Other</name></handlers></extInfo>"#));
            let error = normalize_edt_form(bad.as_bytes()).unwrap_err().to_string();
            assert!(error.contains(event) && error.contains(owner), "{error}");
            if owner == "InputFieldExtInfo" {
                assert!(error.contains("Product"), "{error}");
            }
        }
    }

    #[test]
    fn catalog_creation_event_uses_the_common_form_owner() {
        let source =
            include_bytes!("../tests/fixtures/extension-adoption/catalog-event-owner.form");
        let output = normalize_edt_form(source).unwrap().unwrap();
        let body = read_form(FormDialect::Edt, &output).unwrap();
        assert_eq!(body.events[0].name, "OnCreateAtServer");
        assert_eq!(body.events[0].handler, "ProbeCreation");
        let ext_events = body.root_ext_info.unwrap().events;
        assert_eq!(ext_events[0].name, "OnReadAtServer");
        assert_eq!(ext_events[0].handler, "ProbeRead");
        assert_eq!(ext_events[1].name, "OnWriteAtServer");
        assert_eq!(ext_events[1].handler, "ProbeWrite");
        let native_order: Vec<_> =
            morph1c_core::ir::merge_form_events(&body.events, &ext_events, false)
                .into_iter()
                .map(|event| event.name.as_str())
                .collect();
        assert_eq!(
            native_order,
            ["OnReadAtServer", "OnCreateAtServer", "OnWriteAtServer"]
        );
        assert!(normalize_edt_form(&output).unwrap().is_none());
    }

    #[test]
    fn missing_attribute_access_defaults_independently() {
        for (access, view, edit) in [
            ("", true, true),
            ("<view/>", false, true),
            ("<edit/>", true, false),
            ("<view><common>true</common></view>", true, true),
        ] {
            let form = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form">
  <attributes><name>Note</name><id>1</id><valueType><types>Boolean</types></valueType>{access}</attributes>
</form:Form>"#
            );
            let normalized = normalize_edt_form(form.as_bytes()).unwrap().unwrap();
            let body = read_form(FormDialect::Edt, &normalized).unwrap();
            let attr = &body.data_attributes[0];
            assert_eq!((attr.view_common, attr.edit_common), (view, edit));
            assert!(normalize_edt_form(&normalized).unwrap().is_none());
        }
    }

    #[test]
    fn ordinary_form_defaults_match_the_typed_model() {
        let source =
            include_str!("../tests/fixtures/extension-adoption/ordinary-form-defaults.form");
        let output = normalize_edt_form(source.as_bytes()).unwrap().unwrap();
        let body = read_form(FormDialect::Edt, &output).unwrap();
        assert!(!body.auto_command_bar.unwrap().auto_fill);
        let column = &body.data_attributes[0].columns[0];
        assert!(column.view_common && column.edit_common);
        assert!(column.view_roles.is_empty() && column.edit_roles.is_empty());
        assert!(!String::from_utf8_lossy(&output).contains("<!--"));

        let with_instruction = source.replacen("<!--", "<?probe <!-- literal -->?>\n<!--", 1);
        let output = normalize_edt_form(with_instruction.as_bytes())
            .unwrap()
            .unwrap();
        assert!(String::from_utf8_lossy(&output).contains("<?probe <!-- literal -->?>"));
        assert!(String::from_utf8_lossy(&output).contains("<!-- Source annotation"));

        let restricted = source.replacen("<view><common>true</common></view>", "<view/>", 1);
        let output = normalize_edt_form(restricted.as_bytes()).unwrap().unwrap();
        let error = read_form(FormDialect::Edt, &output).err().unwrap();
        assert!(error.to_string().contains("attribute: no <view>"));
    }
}
