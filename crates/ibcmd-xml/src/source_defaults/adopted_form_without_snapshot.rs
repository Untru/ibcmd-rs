//! EDT writes the item envelopes of an extended form even when there is no
//! resolved counterpart. The native form adds the missing default services.

use std::collections::{BTreeMap, BTreeSet};

use super::adopted_form_commands::{form, snapshot};
use super::adopted_form_data_paths::field;
use super::adopted_form_titles::choice_item;
use super::{attr, elements, namespace};
use crate::source_comparison::source_elements_equal;
use crate::{
    Attribute, AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter,
};

const FIRST_EXTENSION_ID: i32 = 1_000_000;

/// Project borrowed item envelopes after verifying their full visual hierarchy
/// against the managed main form selected by the exact adopted descriptor.
/// Staging uses zero as the placeholder for an anonymous native service.
pub fn project_adopted_form_without_snapshot_with_main(
    expected: &[u8],
    main: &[u8],
) -> Option<Vec<u8>> {
    project_adopted_form_without_snapshot_with_translated_main(expected, main, &[])
}

/// `translated_languages` comes from independently checked, authored EDT ownership.
/// It authorizes only localized row changes in the selected languages.
pub fn project_adopted_form_without_snapshot_with_translated_main(
    expected: &[u8],
    main: &[u8],
    translated_languages: &[String],
) -> Option<Vec<u8>> {
    let main = XmlReader::from_slice(main).ok()?;
    let root = main.root();
    if !form(root) || snapshot(root)?.is_some() {
        return None;
    }
    project(expected, true, false, Some(root), translated_languages)
}

/// The same projection after the native exporter has numbered the services.
pub fn project_adopted_form_without_snapshot_readback(
    expected: &[u8],
    adopted_extended: bool,
) -> Option<Vec<u8>> {
    // Only recognize a skeleton already emitted by the EDT source stage.
    // An authored Designer layout can have no BaseForm and still be complete.
    let skeleton = project(expected, adopted_extended, false, None, &[])?;
    if !crate::equal_ignoring_source_formatting(expected, &skeleton) {
        return None;
    }
    project(expected, adopted_extended, true, None, &[])
}

fn project(
    expected: &[u8],
    adopted_extended: bool,
    numbered: bool,
    main: Option<&XmlElement>,
    translated_languages: &[String],
) -> Option<Vec<u8>> {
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
        let id = attr(item, "id")?
            .parse::<i32>()
            .ok()
            .filter(|id| (1..FIRST_EXTENSION_ID).contains(id))?;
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
    if max_id.checked_add(services)? >= FIRST_EXTENSION_ID {
        return None;
    }
    let mut last_service_id = numbered.then_some(max_id);
    if let Some(main) = main {
        verify_borrowed_layout(root, main, translated_languages)?;
    }
    let replace_features = main.is_some() || numbered;

    // FormXmlWriter visits the auto command bar before the root ChildItems.
    let bar = match (bar, bar_children) {
        (Some(bar), Some(children)) => {
            let children = children.with_children(project_items(
                &buttons,
                &mut last_service_id,
                replace_features,
            )?);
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
        let children = children.with_children(project_items(
            &controls,
            &mut last_service_id,
            replace_features,
        )?);
        projected = replace_child(&projected, children);
    }
    XmlWriter::to_vec(&document.with_root(projected), LexicalPolicy::Preserve).ok()
}

type LayoutIdentity<'a> = (&'a str, i32);
type LayoutPath<'a> = Vec<(&'a str, Option<LayoutIdentity<'a>>)>;

fn verify_borrowed_layout(
    staged: &XmlElement,
    main: &XmlElement,
    translated_languages: &[String],
) -> Option<()> {
    let prefix_matches = |root: &XmlElement, prefix: &str, uri: &str| {
        root.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == prefix)
                && attribute.value() == uri
        })
    };
    let common_prefix =
        |prefix, uri| prefix_matches(staged, prefix, uri) && prefix_matches(main, prefix, uri);
    let translated_languages = if common_prefix("v8", "http://v8.1c.ru/8.1/data/core") {
        translated_languages
    } else {
        &[]
    };
    let typed_choice_lists = common_prefix("xr", "http://v8.1c.ru/8.3/xcf/readable")
        && common_prefix("xsi", "http://www.w3.org/2001/XMLSchema-instance");
    let staged_items = layout_items(staged)?;
    let main_items = layout_items(main)?;
    if let Some(children) = field(staged, "ChildItems")? {
        verify_present_features(
            children,
            field(main, "ChildItems")??,
            translated_languages,
            typed_choice_lists,
        )?;
    }
    for (path, item) in staged_items {
        verify_present_features(
            item,
            main_items.get(&path)?,
            translated_languages,
            typed_choice_lists,
        )?;
    }
    Some(())
}

fn verify_present_features(
    staged: &XmlElement,
    main: &XmlElement,
    translated_languages: &[String],
    typed_choice_lists: bool,
) -> Option<()> {
    if !same_header(staged, main)
        || staged.children().iter().any(|node| {
            !matches!(node, XmlNode::Element(_))
                && !matches!(node, XmlNode::Text(text) if text.value().trim().is_empty())
        })
    {
        return None;
    }
    let mut inherited = elements(main);
    for feature in elements(staged) {
        if feature.name().raw() == "ChildItems" {
            let counterpart = inherited.find(|candidate| same_header(feature, candidate))?;
            verify_present_features(
                feature,
                counterpart,
                translated_languages,
                typed_choice_lists,
            )?;
        } else if attr(feature, "id").is_some() {
            // The descendant is checked independently through its full layout path.
            inherited.find(|candidate| same_header(feature, candidate))?;
        } else {
            inherited.find(|candidate| {
                source_elements_equal(feature, candidate)
                    || same_except_translated_rows(
                        feature,
                        candidate,
                        translated_languages,
                        staged.name().raw() == "ExtendedTooltip",
                    )
                    || (typed_choice_lists
                        && same_except_translated_choice_captions(
                            feature,
                            candidate,
                            translated_languages,
                        ))
            })?;
        }
    }
    Some(())
}

fn same_except_translated_rows(
    staged: &XmlElement,
    main: &XmlElement,
    translated_languages: &[String],
    allow_formatted_title: bool,
) -> bool {
    if translated_languages.is_empty() || !same_header(staged, main) {
        return false;
    }
    let (Some(mut staged), Some(mut main)) = (
        localized_rows(staged, allow_formatted_title),
        localized_rows(main, allow_formatted_title),
    ) else {
        return false;
    };
    let is_untranslated =
        |lang: &&str, _: &mut &str| !translated_languages.iter().any(|target| target == *lang);
    staged.retain(is_untranslated);
    main.retain(is_untranslated);
    !staged.is_empty() && staged == main
}

fn same_except_translated_choice_captions(
    staged: &XmlElement,
    main: &XmlElement,
    translated_languages: &[String],
) -> bool {
    let plain_choice_list = |node: &XmlElement| {
        node.name().raw() == "ChoiceList"
            && node.attributes().is_empty()
            && node.children().iter().all(|child| {
                matches!(child, XmlNode::Element(_))
                    || matches!(child, XmlNode::Text(text) if text.value().trim().is_empty())
            })
    };
    if translated_languages.is_empty() || !plain_choice_list(staged) || !plain_choice_list(main) {
        return false;
    }
    let staged_items: Vec<_> = elements(staged).collect();
    let main_items: Vec<_> = elements(main).collect();
    staged_items.len() == main_items.len()
        && staged_items.iter().zip(main_items).all(|(staged, main)| {
            if source_elements_equal(staged, main) {
                return true;
            }
            let (Some((staged, staged_title)), Some((main, main_title))) =
                (typed_choice_item(staged), typed_choice_item(main))
            else {
                return false;
            };
            source_elements_equal(&staged, &main)
                && same_except_translated_rows(
                    staged_title,
                    main_title,
                    translated_languages,
                    false,
                )
        })
}

fn typed_choice_item(item: &XmlElement) -> Option<(XmlElement, &XmlElement)> {
    let mut values = elements(item).filter(|child| child.name().raw() == "xr:Value");
    let value = values.next()?;
    if values.next().is_some()
        || value.attributes().len() != 1
        || attr(value, "xsi:type") != Some("FormChoiceListDesTimeValue")
    {
        return None;
    }
    let (unlocalized, title) = choice_item(item)?;
    Some((unlocalized, title?))
}

fn localized_rows(node: &XmlElement, allow_formatted_title: bool) -> Option<BTreeMap<&str, &str>> {
    let title_format = attr(node, "formatted");
    let title = node.name().raw() == "Title"
        && node.attributes().len() == 1
        && (title_format == Some("false") || allow_formatted_title && title_format == Some("true"));
    if !node.attributes().is_empty() && !title {
        return None;
    }
    let nodes = |node: &XmlElement| {
        node.children().iter().all(|child| {
            matches!(child, XmlNode::Element(_))
                || matches!(child, XmlNode::Text(text) if text.value().trim().is_empty())
        })
    };
    if !nodes(node) {
        return None;
    }
    let mut rows = BTreeMap::new();
    for row in elements(node) {
        if row.name().raw() != "v8:item" || !row.attributes().is_empty() || !nodes(row) {
            return None;
        }
        let children: Vec<_> = elements(row).collect();
        let [language, content] = children.as_slice() else {
            return None;
        };
        if language.name().raw() != "v8:lang"
            || content.name().raw() != "v8:content"
            || !language.attributes().is_empty()
            || !content.attributes().is_empty()
        {
            return None;
        }
        let [XmlNode::Text(language)] = language.children() else {
            return None;
        };
        let value = match content.children() {
            [] => "",
            [XmlNode::Text(text)] => text.value(),
            _ => return None,
        };
        if rows.insert(language.value(), value).is_some() {
            return None;
        }
    }
    (!rows.is_empty()).then_some(rows)
}

fn same_header(staged: &XmlElement, main: &XmlElement) -> bool {
    staged.name() == main.name()
        && staged.attributes().len() == main.attributes().len()
        && staged
            .attributes()
            .iter()
            .all(|attribute| main.attributes().contains(attribute))
}

fn layout_items(root: &XmlElement) -> Option<BTreeMap<LayoutPath<'_>, &XmlElement>> {
    let mut pending = Vec::new();
    for key in ["AutoCommandBar", "ChildItems"] {
        if let Some(item) = field(root, key)? {
            pending.push((item, Vec::new()));
        }
    }
    let mut items = BTreeMap::new();
    while let Some((item, mut path)) = pending.pop() {
        let kind = item.name().raw();
        let in_items = path.last().is_some_and(|&(kind, _)| kind == "ChildItems");
        let identity = match attr(item, "id") {
            Some(id) => {
                let id: i32 = id.parse().ok()?;
                let name = attr(item, "name").filter(|name| !name.is_empty())?;
                let valid = (1..FIRST_EXTENSION_ID).contains(&id)
                    || (kind == "AutoCommandBar" && id == -1)
                    || (matches!(kind, "ContextMenu" | "ExtendedTooltip") && id == 0);
                (valid && namespace(item).is_none() && item.name().prefix().is_none())
                    .then_some(Some((name, id)))?
            }
            None if !in_items
                && !matches!(kind, "AutoCommandBar" | "ContextMenu" | "ExtendedTooltip") =>
            {
                None
            }
            None => return None,
        };
        path.push((kind, identity));
        if identity.is_some() && items.insert(path.clone(), item).is_some() {
            return None;
        }
        pending.extend(elements(item).map(|child| (child, path.clone())));
    }
    Some(items)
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

fn project_items(
    items: &[&XmlElement],
    last_service_id: &mut Option<i32>,
    replace_features: bool,
) -> Option<Vec<XmlNode>> {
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
            let projected = item.with_children(services);
            let empty = item
                .children()
                .iter()
                .all(|node| matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()));
            (replace_features || empty || source_elements_equal(item, &projected))
                .then_some(XmlNode::Element(projected))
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
        let compile = project_adopted_form_without_snapshot_with_main(OWN, OWN).unwrap();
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
        assert!(project_adopted_form_without_snapshot_readback(OWN, false).is_none());
        assert!(project_adopted_form_without_snapshot_readback(OWN, true).is_none());
        let form = std::str::from_utf8(OWN)
            .unwrap()
            .replace("</Form>", "<BaseForm version=\"2.20\"/></Form>");
        assert!(project_adopted_form_without_snapshot_with_main(form.as_bytes(), OWN).is_none());
        let unsupported = std::str::from_utf8(OWN).unwrap().replace("Pages", "Table");
        assert!(
            project_adopted_form_without_snapshot_with_main(unsupported.as_bytes(), OWN).is_none()
        );
        let display = std::str::from_utf8(OWN)
            .unwrap()
            .replace(r#"id="72""#, r#"id="72" DisplayImportance="High""#);
        assert!(project_adopted_form_without_snapshot_with_main(display.as_bytes(), OWN).is_none());
    }

    #[test]
    fn missing_counterpart_preserves_owned_and_unverified_items() {
        let source = std::str::from_utf8(OWN).unwrap();
        for changed in [
            source.replace(r#"id="72""#, r#"id="1000000""#),
            source.replace(r#"id="72""#, r#"id="999999""#),
            source.replace(r#"id="500""#, r#"id="1000001""#),
            source.replace(r#"name="Nested""#, r#"name="Owned""#),
            source.replace(r#"<InputField name="Nested" id="500"/>"#, r#"<InputField name="Nested" id="500"><DataPath>Owned</DataPath></InputField>"#),
            source.replace(r#"Object.Organization"#, r#"OwnedOrganization"#),
            source.replace(r#"Form.Command.Accept"#, r#"Form.Command.Owned"#),
            source.replace(r#"<Type>Hyperlink</Type>"#, r#"<Type>Hyperlink</Type><Visible>false</Visible>"#),
            source.replace(r#"<InputField name="Nested" id="500"/>"#, r#"<InputField name="Nested" id="500"><Title>Owned title</Title></InputField>"#),
            source.replace(r#"<InputField name="Nested" id="500"/>"#, r#"<InputField name="Nested" id="500"><NewFeature enabled="true"/></InputField>"#),
            source.replace(r#"<Page name="Unused" id="133"/>"#, r#"<Page name="Unused" id="133"/><Page name="Owned" id="134"/>"#),
            source.replace(r#"<InputField name="Nested" id="500"/>"#, "")
                .replace(r#"<Page name="Unused" id="133"/>"#, r#"<Page name="Unused" id="133"><ChildItems><InputField name="Nested" id="500"/></ChildItems></Page>"#),
        ] {
            assert!(project_adopted_form_without_snapshot_with_main(changed.as_bytes(), OWN).is_none());
        }
        let high_nested = source.replace(r#"id="500""#, r#"id="1000001""#);
        assert!(
            project_adopted_form_without_snapshot_with_main(
                high_nested.as_bytes(),
                high_nested.as_bytes()
            )
            .is_none()
        );
    }

    #[test]
    fn main_layout_may_supply_additional_unmodified_features() {
        let main = std::str::from_utf8(OWN).unwrap().replace(
            "<Type>Hyperlink</Type>",
            "<Type>Hyperlink</Type><Visible>false</Visible><Title>Inherited</Title>",
        );
        assert!(project_adopted_form_without_snapshot_with_main(OWN, main.as_bytes()).is_some());
        let changed = main.replace("<Title>Inherited</Title>", "<Title>Local</Title>");
        assert!(
            project_adopted_form_without_snapshot_with_main(changed.as_bytes(), main.as_bytes())
                .is_none()
        );
    }

    #[test]
    fn translated_layout_proof_applies_only_to_selected_localized_rows() {
        let source = std::str::from_utf8(OWN).unwrap().replace(
            r#"version="2.20">"#,
            r#"xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">"#,
        );
        let title = "<Title formatted='false'><v8:item><v8:lang>en</v8:lang><v8:content>Organization</v8:content></v8:item></Title>";
        let main = source.replace("</DataPath>", &format!("</DataPath>{title}"));
        let translated = main.replace(
            "</Title>",
            "<v8:item><v8:lang>ro</v8:lang><v8:content>Organizație</v8:content></v8:item></Title>",
        );
        let selected = ["ro".to_owned()];
        assert!(
            project_adopted_form_without_snapshot_with_main(translated.as_bytes(), main.as_bytes())
                .is_none()
        );
        assert!(
            project_adopted_form_without_snapshot_with_translated_main(
                translated.as_bytes(),
                main.as_bytes(),
                &selected
            )
            .is_some()
        );
        for changed in [
            translated.replace("<v8:lang>ro", "<v8:lang>de"),
            translated.replace("<v8:content>Organization", "<v8:content>Owned title"),
            translated.replace("Object.Organization", "Object.Owned"),
            translated.replace("http://v8.1c.ru/8.1/data/core", "urn:not-localized-data"),
            translated.replace("<v8:item>", "<v8:item flag='true'>"),
            translated.replace("formatted='false'", "formatted='true'"),
        ] {
            assert!(
                project_adopted_form_without_snapshot_with_translated_main(
                    changed.as_bytes(),
                    main.as_bytes(),
                    &selected
                )
                .is_none()
            );
        }
    }

    #[test]
    fn translated_layout_proof_checks_choice_metadata_separately_from_captions() {
        let source = std::str::from_utf8(OWN).unwrap().replace(
            r#"version="2.20">"#,
            r#"xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">"#,
        );
        let choice = |option: &str| {
            format!(
                r#"<xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation><v8:item><v8:lang>en</v8:lang><v8:content>{option}</v8:content></v8:item></Presentation><Value xsi:type="xr:DesignTimeRef">Enum.Method.EnumValue.{option}</Value></xr:Value></xr:Item>"#
            )
        };
        let first = choice("Pickup");
        let second = choice("Delivery");
        let translated_first = first.replace(
            "</Presentation>",
            "<v8:item><v8:lang>ro</v8:lang><v8:content>Ridicare</v8:content></v8:item></Presentation>",
        );
        let form = |choices: &str| {
            source.replace(
                "</DataPath>",
                &format!("</DataPath><ChoiceList>{choices}</ChoiceList>"),
            )
        };
        let main = form(&format!("{first}{second}"));
        let translated = form(&format!("{translated_first}{second}"));
        let selected = ["ro".to_owned()];
        let project = |form: &str| {
            project_adopted_form_without_snapshot_with_translated_main(
                form.as_bytes(),
                main.as_bytes(),
                &selected,
            )
        };
        assert!(project(&translated).is_some());
        for changed in [
            translated.replace("EnumValue.Pickup", "EnumValue.Other"),
            translated.replace("<v8:content>Pickup", "<v8:content>Other"),
            translated.replace("<v8:lang>ro", "<v8:lang>de"),
            translated.replace("<xr:CheckState>0", "<xr:CheckState>1"),
            translated.replace("FormChoiceListDesTimeValue", "AnotherValue"),
            translated.replace("http://v8.1c.ru/8.3/xcf/readable", "urn:not-readable"),
            form(&format!("{second}{translated_first}")),
            form(&translated_first),
        ] {
            assert!(project(&changed).is_none());
        }
    }

    #[test]
    fn translated_layout_proof_accepts_scalar_formatted_tooltip_titles() {
        let source = std::str::from_utf8(OWN).unwrap().replace(
            r#"version="2.20">"#,
            r#"xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">"#,
        );
        let form = |translation: &str| {
            source.replace(
                "</DataPath>",
                &format!(
                    r#"</DataPath><ExtendedTooltip name="OrganizationHelp" id="51"><Title formatted="true"><v8:item><v8:lang>en</v8:lang><v8:content>Enter the organization.</v8:content></v8:item>{translation}</Title></ExtendedTooltip>"#
                ),
            )
        };
        let main = form("");
        let translated = form(
            "<v8:item><v8:lang>ro</v8:lang><v8:content>Completați organizația.</v8:content></v8:item>",
        );
        let selected = ["ro".to_owned()];
        let project = |source: &str, main: &str| {
            project_adopted_form_without_snapshot_with_translated_main(
                source.as_bytes(),
                main.as_bytes(),
                &selected,
            )
        };
        assert!(project(&translated, &main).is_some());
        for changed in [
            translated.replace("Enter the organization.", "Changed source."),
            translated.replace(r#"formatted="true""#, r#"formatted="false""#),
            translated.replace("<v8:content>Completați", "<v8:content><item/>Completați"),
        ] {
            assert!(project(&changed, &main).is_none());
        }
        let ordinary_title = |xml: &str| {
            xml.replace(r#"<ExtendedTooltip name="OrganizationHelp" id="51">"#, "")
                .replace("</Title></ExtendedTooltip>", "</Title>")
        };
        assert!(project(&ordinary_title(&translated), &ordinary_title(&main)).is_none());
    }
}
