//! EDT writes the item envelopes of an extended form even when there is no
//! resolved counterpart. The native form adds the missing default services.

use std::collections::BTreeSet;

use super::adopted_form_commands::{form, snapshot};
use super::adopted_form_data_paths::field;
use super::{attr, elements, namespace};
use crate::{Attribute, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter};

/// `adopted_extended` comes from the managed form's metadata descriptor.
/// Staging uses zero as the placeholder for an anonymous native service.
pub fn project_adopted_form_without_snapshot(
    expected: &[u8],
    adopted_extended: bool,
) -> Option<Vec<u8>> {
    project(expected, adopted_extended, false)
}

/// The same projection after the native exporter has numbered the services.
pub fn project_adopted_form_without_snapshot_readback(
    expected: &[u8],
    adopted_extended: bool,
) -> Option<Vec<u8>> {
    // Only recognize a skeleton already emitted by the EDT source stage.
    // An authored Designer layout can have no BaseForm and still be complete.
    let skeleton = project(expected, adopted_extended, false)?;
    if !crate::equal_ignoring_source_formatting(expected, &skeleton) {
        return None;
    }
    project(expected, adopted_extended, true)
}

fn project(expected: &[u8], adopted_extended: bool, numbered: bool) -> Option<Vec<u8>> {
    if !adopted_extended {
        return None;
    }
    let document = XmlReader::from_slice(expected).ok()?;
    let root = document.root();
    if !form(root) || snapshot(root)?.is_some() {
        return None;
    }
    let bar = field(root, "AutoCommandBar")?;
    if bar.is_some_and(|bar| attr(bar, "id") != Some("-1")) {
        return None;
    }
    let bar_children = match bar {
        Some(bar) => field(bar, "ChildItems")?,
        None => None,
    };
    let form_children = field(root, "ChildItems")?;
    let buttons = items(bar_children, &["Button"])?;
    let controls = items(form_children, &["UsualGroup", "InputField", "Pages"])?;
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut services = 0;
    for item in buttons.iter().chain(&controls) {
        let name = attr(item, "name").filter(|name| !name.is_empty())?;
        let id = attr(item, "id")?.parse::<i32>().ok().filter(|id| *id > 0)?;
        if item.attributes().len() != 2 || !names.insert(name) || !ids.insert(id) {
            return None;
        }
        services += if item.name().raw() == "InputField" {
            2
        } else {
            1
        };
    }
    let max_id = *ids.last()?;
    max_id.checked_add(services)?;
    let mut last_service_id = numbered.then_some(max_id);

    // FormXmlWriter visits the auto command bar before the root ChildItems.
    let bar = match (bar, bar_children) {
        (Some(bar), Some(children)) => {
            let children = children.with_children(project_items(&buttons, &mut last_service_id)?);
            Some(replace_child(bar, children))
        }
        (bar, None) => bar.cloned(),
        (None, Some(_)) => return None,
    };
    let mut projected = root.clone();
    if let Some(bar) = bar {
        projected = replace_child(&projected, bar);
    }
    if let Some(children) = form_children {
        let children = children.with_children(project_items(&controls, &mut last_service_id)?);
        projected = replace_child(&projected, children);
    }
    XmlWriter::to_vec(&document.with_root(projected), LexicalPolicy::Preserve).ok()
}

fn items<'a>(container: Option<&'a XmlElement>, supported: &[&str]) -> Option<Vec<&'a XmlElement>> {
    let Some(container) = container else {
        return Some(Vec::new());
    };
    if !container.attributes().is_empty() {
        return None;
    }
    elements(container)
        .map(|item| {
            (namespace(item).is_none() && supported.contains(&item.name().raw())).then_some(item)
        })
        .collect()
}

fn project_items(items: &[&XmlElement], last_service_id: &mut Option<i32>) -> Option<Vec<XmlNode>> {
    items
        .iter()
        .map(|item| {
            let name = attr(item, "name")?;
            let mut services = Vec::new();
            match item.name().raw() {
                "Button" => {
                    services.push(text_element(
                        "Type",
                        ibcmd_schema::form_source_defaults::DESIGNER_BUTTON_TYPE,
                    )?);
                    services.push(text_element("CommandName", "0")?);
                }
                "InputField" => services.push(service("ContextMenu", name, last_service_id)?),
                _ => {}
            }
            services.push(service("ExtendedTooltip", name, last_service_id)?);
            Some(XmlNode::Element(item.with_children(services)))
        })
        .collect()
}

fn text_element(name: &str, value: &str) -> Option<XmlNode> {
    Some(XmlNode::Element(XmlElement::with_parts(
        QName::new(name).ok()?,
        Vec::new(),
        vec![XmlNode::text(value)],
    )))
}

fn service(kind: &str, owner: &str, last_id: &mut Option<i32>) -> Option<XmlNode> {
    let id = match last_id {
        Some(id) => {
            *id += 1;
            *id
        }
        None => 0,
    };
    Some(XmlNode::Element(XmlElement::with_parts(
        QName::new(kind).ok()?,
        vec![
            Attribute::ordinary(QName::new("name").ok()?, format!("{owner}{kind}")),
            Attribute::ordinary(QName::new("id").ok()?, id.to_string()),
        ],
        Vec::new(),
    )))
}

fn replace_child(parent: &XmlElement, child: XmlElement) -> XmlElement {
    let children = parent
        .children()
        .iter()
        .map(|node| match node {
            XmlNode::Element(element) if element.name() == child.name() => {
                XmlNode::Element(child.clone())
            }
            _ => node.clone(),
        })
        .collect();
    parent.with_children(children)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equal_ignoring_source_formatting;

    const OWN: &[u8] = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
        <WindowOpeningMode>LockOwnerWindow</WindowOpeningMode><AutoTitle>false</AutoTitle>
        <AutoCommandBar name="FormCommandBar" id="-1"><ChildItems>
            <Button name="Accept" id="41"><Type>Hyperlink</Type><CommandName>Form.Command.Accept</CommandName></Button>
            <Button name="Save" id="23"><CommandName>Form.StandardCommand.Write</CommandName></Button>
        </ChildItems></AutoCommandBar>
        <ChildItems>
            <UsualGroup name="History" id="72"><ChildItems><InputField name="Nested" id="500"/></ChildItems></UsualGroup>
            <InputField name="Organization" id="32"><DataPath>Object.Organization</DataPath></InputField>
            <Pages name="MainPages" id="119"><ChildItems><Page name="Unused" id="133"/></ChildItems></Pages>
        </ChildItems><Attributes/>
    </Form>"#;

    #[test]
    fn missing_counterpart_keeps_item_envelopes_and_native_service_order() {
        let compile = project_adopted_form_without_snapshot(OWN, true).unwrap();
        let dump = project_adopted_form_without_snapshot_readback(&compile, true).unwrap();
        let expected = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
            <WindowOpeningMode>LockOwnerWindow</WindowOpeningMode><AutoTitle>false</AutoTitle>
            <AutoCommandBar name="FormCommandBar" id="-1"><ChildItems>
                <Button name="Accept" id="41"><Type>UsualButton</Type><CommandName>0</CommandName><ExtendedTooltip name="AcceptExtendedTooltip" id="120"/></Button>
                <Button name="Save" id="23"><Type>UsualButton</Type><CommandName>0</CommandName><ExtendedTooltip name="SaveExtendedTooltip" id="121"/></Button>
            </ChildItems></AutoCommandBar>
            <ChildItems>
                <UsualGroup name="History" id="72"><ExtendedTooltip name="HistoryExtendedTooltip" id="122"/></UsualGroup>
                <InputField name="Organization" id="32"><ContextMenu name="OrganizationContextMenu" id="123"/><ExtendedTooltip name="OrganizationExtendedTooltip" id="124"/></InputField>
                <Pages name="MainPages" id="119"><ExtendedTooltip name="MainPagesExtendedTooltip" id="125"/></Pages>
            </ChildItems><Attributes/>
        </Form>"#;
        assert!(equal_ignoring_source_formatting(&dump, expected.as_bytes()));
        let expected = (120..=125).fold(expected.to_string(), |xml, id| {
            xml.replace(&format!("id=\"{id}\""), "id=\"0\"")
        });
        assert!(equal_ignoring_source_formatting(
            &compile,
            expected.as_bytes()
        ));
    }

    #[test]
    fn ordinary_forms_and_forms_with_a_counterpart_keep_their_full_layout() {
        assert!(project_adopted_form_without_snapshot(OWN, false).is_none());
        assert!(project_adopted_form_without_snapshot_readback(OWN, false).is_none());
        assert!(project_adopted_form_without_snapshot_readback(OWN, true).is_none());
        let form = std::str::from_utf8(OWN)
            .unwrap()
            .replace("</Form>", "<BaseForm version=\"2.20\"/></Form>");
        assert!(project_adopted_form_without_snapshot(form.as_bytes(), true).is_none());
        let unsupported = std::str::from_utf8(OWN).unwrap().replace("Pages", "Table");
        assert!(project_adopted_form_without_snapshot(unsupported.as_bytes(), true).is_none());
        let display = std::str::from_utf8(OWN)
            .unwrap()
            .replace(r#"id="72""#, r#"id="72" DisplayImportance="High""#);
        assert!(project_adopted_form_without_snapshot(display.as_bytes(), true).is_none());
    }
}
