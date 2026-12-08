//! Refresh model-backed layout properties of a detached adopted form.
use std::collections::{BTreeMap, BTreeSet};

use super::adopted_form_commands::{Control, controls, form, rewrite, snapshot};
use super::adopted_form_data_paths::field;
use super::{attr, elements, scalar};
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const LAYOUT_PROPERTIES: &[&str] = &[
    "Enabled",
    "Visible",
    "United",
    "HorizontalStretch",
    "VerticalStretch",
    "HorizontalSpacing",
    "VerticalAlign",
    "GroupVerticalAlign",
    "ToolTipRepresentation",
    "Width",
    "Height",
    "AutoMaxWidth",
    "AutoMaxHeight",
    "MaxWidth",
    "MaxHeight",
    "ShowTitle",
];

fn item_layout_properties(kind: &str) -> &'static [&'static str] {
    match kind {
        "UsualGroup" => &["Group", "Representation", "EnableContentChange"],
        "Table" => &["AutoAddIncomplete", "AutoInsertNewRow"],
        "InputField" => &[
            "TitleHeight",
            "DropListButton",
            "ChoiceButton",
            "ChoiceButtonRepresentation",
            "EditTextUpdate",
        ],
        "Button" => &["LocationInCommandBar"],
        _ => &[],
    }
}

/// The EDT synchronization computer refreshes automatic BaseForm features
/// from the current main form. Match controls by model name in the same
/// hierarchy, and project only scalar layout shared by main and active.
pub fn project_inherited_form_layout(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let inherited = XmlReader::from_slice(inherited).ok()?;
    let (own, main) = (expected.root(), inherited.root());
    if !form(own) || !form(main) {
        return None;
    }
    let base = snapshot(own)??;
    let saved_controls = controls(base)?;
    let own_controls = controls(own)?;
    let main_controls = controls(main)?;
    let mut layouts = BTreeMap::new();
    let mut identities = BTreeMap::new();
    let mut group_types = BTreeMap::new();
    if scalar(own, "UseForFoldersAndItems") == Some("Items") {
        let properties = shared_layout(base, own, main, std::iter::once("UseForFoldersAndItems"));
        if !properties.is_empty() {
            layouts.insert(base as *const XmlElement, (main, properties));
        }
    }
    let tooltip_ids = saved_controls.iter().filter_map(|control| {
        attr(field(control.node, "ExtendedTooltip")??, "id")?
            .parse::<i64>()
            .ok()
    });
    let item_id = |control: &Control<'_>| attr(control.node, "id")?.parse::<i64>().ok();
    let mut occupied_item_ids: BTreeSet<_> = saved_controls
        .iter()
        .filter_map(item_id)
        .chain(tooltip_ids.clone())
        .collect();
    // A native snapshot can use the same ID for a tooltip and a context menu.
    let mut occupied_tooltip_ids: BTreeSet<_> = saved_controls
        .iter()
        .filter(|control| control.node.name().raw() != "ContextMenu")
        .filter_map(item_id)
        .chain(tooltip_ids)
        .collect();
    for saved in &saved_controls {
        let Some(active) = unique_counterpart(&own_controls, saved) else {
            continue;
        };
        let Some(main) = matching_main_form_item(&main_controls, active) else {
            continue;
        };
        let &(_, saved_id, _) = saved.path.last()?;
        let &(kind, active_id, _) = active.path.last()?;
        if !(1..1_000_000).contains(&saved_id)
            || matching_main_form_item(&own_controls, active).is_none()
        {
            continue;
        }
        if saved.node.name().raw() == "Page" && kind == "UsualGroup" {
            if !elements(saved.node).all(|node| {
                matches!(
                    node.name().raw(),
                    "Visible" | "Title" | "Group" | "ShowTitle" | "ExtendedTooltip" | "ChildItems"
                )
            }) {
                continue;
            }
            group_types.insert(saved.node as *const XmlElement, active.node.name());
        }
        let properties = shared_layout(
            saved.node,
            active.node,
            main.node,
            LAYOUT_PROPERTIES
                .iter()
                .chain(item_layout_properties(kind))
                .copied(),
        );
        if !properties.is_empty() {
            layouts.insert(saved.node as *const XmlElement, (main.node, properties));
        }
        if let Some((identity, _)) =
            refreshed_identity(saved.node, active.node, main.node, &mut occupied_item_ids)
        {
            identities.insert(saved.node as *const XmlElement, identity);
            if kind != "ContextMenu" {
                occupied_tooltip_ids.insert(active_id);
            }
        }
        // ExtendedTooltip is contained by its visual item in EDT. Refresh a
        // service ID only with matching identities from both current models.
        if let (Some(Some(saved)), Some(Some(active)), Some(Some(main))) = (
            field(saved.node, "ExtendedTooltip"),
            field(active.node, "ExtendedTooltip"),
            field(main.node, "ExtendedTooltip"),
        ) && attr(saved, "name").is_some_and(|name| {
            attr(active, "name") == Some(name) && attr(main, "name") == Some(name)
        }) && attr(active, "id").is_some_and(|id| attr(main, "id") == Some(id))
        {
            if let Some((identity, id)) =
                refreshed_identity(saved, active, main, &mut occupied_tooltip_ids)
            {
                identities.insert(saved as *const XmlElement, identity);
                occupied_item_ids.insert(id);
            }
            let properties = shared_layout(saved, active, main, LAYOUT_PROPERTIES.iter().copied());
            if !properties.is_empty() {
                layouts.insert(saved as *const XmlElement, (main, properties));
            }
        }
    }
    if layouts.is_empty() && identities.is_empty() && group_types.is_empty() {
        return None;
    }
    let projected_base = rewrite(base, &|node, children| {
        for (child, original) in children.iter_mut().zip(node.children()) {
            let (XmlNode::Element(element), XmlNode::Element(original)) = (child, original) else {
                continue;
            };
            let item = original as *const XmlElement;
            let identity = identities.get(&item).copied();
            let kind = group_types.get(&item).copied();
            if identity.is_some() || kind.is_some() {
                *element = XmlElement::with_parts(
                    kind.unwrap_or(element.name()).clone(),
                    identity.unwrap_or(element).attributes().to_vec(),
                    element.children().to_vec(),
                );
            }
        }
        if let Some((main, properties)) = layouts.get(&(node as *const XmlElement)) {
            for (name, replacement) in properties {
                write_property(children, name, *replacement, main);
            }
        }
    });
    let children = own
        .children()
        .iter()
        .map(|child| match child {
            XmlNode::Element(element) if std::ptr::eq(element, base) => {
                XmlNode::Element(projected_base.clone())
            }
            _ => child.clone(),
        })
        .collect();
    XmlWriter::to_vec(
        &expected.with_root(own.with_children(children)),
        LexicalPolicy::Preserve,
    )
    .ok()
}

// The current model can insert or relocate a group without changing the identity of its item.
// EDT looks up the item by model name across the form. Require its current ID and kind as well.
pub(super) fn matching_main_form_item<'scope, 'xml>(
    controls: &'scope [Control<'xml>],
    active: &Control<'_>,
) -> Option<&'scope Control<'xml>> {
    let &(_, id, name) = active.path.last()?;
    if !(1..1_000_000).contains(&id) {
        return None;
    }
    let mut matches = controls.iter().filter(|control| {
        control
            .path
            .last()
            .is_some_and(|&(_, other_id, other_name)| other_id == id || other_name == name)
    });
    let current = matches.next()?;
    (matches.next().is_none() && current.path.last() == active.path.last()).then_some(current)
}

fn shared_layout<'a>(
    saved: &XmlElement,
    active: &'a XmlElement,
    main: &XmlElement,
    keys: impl Iterator<Item = &'static str>,
) -> Vec<(&'static str, Option<&'a XmlElement>)> {
    keys.filter_map(|key| {
        let previous = scalar_property(saved, key)?;
        let current = scalar_property(active, key)?;
        (previous != current && scalar_property(main, key)? == current)
            .then_some((key, field(active, key)?))
    })
    .collect()
}

fn refreshed_identity<'a>(
    saved: &XmlElement,
    active: &'a XmlElement,
    main: &XmlElement,
    occupied: &mut BTreeSet<i64>,
) -> Option<(&'a XmlElement, i64)> {
    let proposed = attr(active, "id")?;
    let proposed_id = proposed.parse::<i64>().ok()?;
    let name = attr(main, "name")?;
    let identity_only = |element: &XmlElement| {
        element.attributes().iter().all(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if matches!(name.raw(), "id" | "name"))
        })
    };
    (attr(main, "id") == Some(proposed)
        && attr(saved, "id").is_some_and(|id| id != proposed)
        && attr(saved, "name") == Some(name)
        && attr(active, "name") == Some(name)
        && (1..1_000_000).contains(&proposed_id)
        && identity_only(saved)
        && identity_only(active)
        && occupied.insert(proposed_id))
    .then_some((active, proposed_id))
}

fn unique_counterpart<'a, 'xml>(
    controls: &'a [Control<'xml>],
    saved: &Control<'_>,
) -> Option<&'a Control<'xml>> {
    let &(_, _, name) = saved.path.last()?;
    let mut matches = controls.iter().filter(|other| {
        other
            .path
            .last()
            .is_some_and(|(_, _, other_name)| *other_name == name)
    });
    let current = matches.next()?;
    (matches.next().is_none()
        && current.path.len() == saved.path.len()
        && current.path.iter().zip(&saved.path).enumerate().all(
            |(
                index,
                (&(current_kind, current_id, current_name), &(saved_kind, saved_id, saved_name)),
            )| {
                current_name == saved_name
                    && (current_kind == saved_kind
                        || (index + 1 == saved.path.len()
                            && current_id == saved_id
                            && saved_kind == "Page"
                            && current_kind == "UsualGroup"))
            },
        ))
    .then_some(current)
}

fn scalar_property<'a>(node: &'a XmlElement, name: &str) -> Option<Option<&'a str>> {
    match field(node, name)? {
        Some(_) => scalar(node, name).map(Some),
        None => Some(None),
    }
}

fn write_property(
    children: &mut Vec<XmlNode>,
    name: &str,
    replacement: Option<&XmlElement>,
    main: &XmlElement,
) {
    let is_property =
        |node: &XmlNode| matches!(node, XmlNode::Element(element) if element.name().raw() == name);
    if let Some(index) = children.iter().position(is_property) {
        if let Some(replacement) = replacement {
            children[index] = XmlNode::Element(replacement.clone());
        } else {
            children.remove(index);
        }
        return;
    }
    if let Some(replacement) = replacement {
        // Active controls may omit an inherited command that still determines
        // the native position of a layout property in the saved counterpart.
        let successors = elements(main)
            .skip_while(|element| element.name().raw() != name)
            .skip(1);
        let index = successors
            .filter_map(|next| {
                children.iter().position(|child| {
                matches!(child, XmlNode::Element(element) if element.name() == next.name())
            })
            })
            .next()
            .unwrap_or(children.len());
        children.insert(index, XmlNode::Element(replacement.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::project_inherited_form_layout as project;

    #[test]
    fn inserts_enabled_before_the_saved_inherited_command() {
        use crate::source_defaults::{
            project_implicit_button_command_names, project_inherited_form_bindings,
        };

        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let button = |fields: &str| {
            format!(
                "<ChildItems><Button name='Resolve' id='7'><Type>UsualButton</Type>{fields}<ExtendedTooltip name='ResolveTooltip' id='8'/></Button></ChildItems>"
            )
        };
        let active = button("<Enabled>false</Enabled>");
        let saved = button("<CommandName>Form.Command.Resolve</CommandName>");
        let main = wrap(&format!(
            "{}<Commands><Command name='Resolve' id='10'/></Commands>",
            button("<Enabled>false</Enabled><CommandName>Form.Command.Resolve</CommandName>")
        ));
        let extended = |active: &str, saved: &str| {
            wrap(&format!(
                "{active}<BaseForm version='2.20'>{saved}</BaseForm>"
            ))
        };
        let authored = extended(&active, &saved);
        let inherited = project_inherited_form_bindings(authored.as_bytes(), main.as_bytes())
            .expect("saved inherited command is written as zero");
        let projected = project(&inherited, main.as_bytes()).unwrap();
        let native_button = button("<Enabled>false</Enabled><CommandName>0</CommandName>");
        let native = extended(&native_button, &native_button);
        let normalized = project_implicit_button_command_names(&projected, native.as_bytes())
            .expect("the active inherited command remains absent from source");
        assert!(crate::equal_ignoring_source_formatting(
            &normalized,
            native.as_bytes()
        ));
    }

    #[test]
    fn refreshes_shared_snapshot_layout_without_replacing_an_active_override() {
        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let fields = |id, width, enabled, tip: &str| {
            format!(
                "<ChildItems><InputField name='Probe' id='{id}'><Width>{width}</Width><Enabled>{enabled}</Enabled>{tip}</InputField></ChildItems>"
            )
        };
        let current_tooltip = "<ToolTipRepresentation>Button</ToolTipRepresentation><ExtendedTooltip name='ProbeExtendedTooltip' id='16'/>";
        let active = fields(15, 7, true, current_tooltip);
        let old = fields(
            13,
            4,
            true,
            "<ExtendedTooltip name='ProbeExtendedTooltip' id='14'/>",
        );
        let main = wrap(&fields(15, 7, false, current_tooltip));
        let original = wrap(&format!(
            "{active}<BaseForm version='2.20'>{old}</BaseForm>"
        ));
        let result = project(original.as_bytes(), main.as_bytes()).unwrap();
        let output = crate::XmlReader::from_slice(&result).unwrap();
        let base = super::snapshot(output.root()).unwrap().unwrap();
        let saved = super::controls(base).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].path, vec![("InputField", 15, "Probe")]);
        assert_eq!(super::scalar(saved[0].node, "Width"), Some("7"));
        assert_eq!(super::scalar(saved[0].node, "Enabled"), Some("true"));
        assert_eq!(
            super::scalar(saved[0].node, "ToolTipRepresentation"),
            Some("Button")
        );
        let tooltip = super::field(saved[0].node, "ExtendedTooltip")
            .unwrap()
            .unwrap();
        assert_eq!(super::attr(tooltip, "id"), Some("16"));
    }

    #[test]
    fn refreshes_moved_borrowed_items_and_preserves_unproven_values() {
        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let field = |id, width, tip_id, tip_fields: &str| {
            format!(
                "<InputField name='Counterparty' id='{id}'><Width>{width}</Width><ContextMenu name='CounterpartyMenu' id='22'/><ExtendedTooltip name='CounterpartyTip' id='{tip_id}'>{tip_fields}</ExtendedTooltip></InputField>"
            )
        };
        let panel = |name, body: &str| {
            format!(
                "<ChildItems><UsualGroup name='{name}' id='10'><ChildItems>{body}</ChildItems></UsualGroup></ChildItems>"
            )
        };
        let main = wrap(&panel(
            "MainPanel",
            &field(21, 12, 22, "<MaxWidth>40</MaxWidth>"),
        ));
        let derived = panel("OtherPanel", &field(21, 12, 22, "<MaxWidth>40</MaxWidth>"));
        let snapshot = panel("OtherPanel", &field(11, 6, 12, ""));
        let borrowed = wrap(&format!(
            "{derived}<BaseForm version='2.20'>{snapshot}</BaseForm>"
        ));
        let projected = project(borrowed.as_bytes(), main.as_bytes()).unwrap();
        let expected = wrap(&format!(
            "{derived}<BaseForm version='2.20'>{derived}</BaseForm>"
        ));
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
        let different = main.replace("id='21'", "id='31'");
        assert!(project(borrowed.as_bytes(), different.as_bytes()).is_none());
    }

    #[test]
    fn refreshes_a_saved_page_when_both_current_models_have_a_usual_group() {
        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let controls = |kind, fields: &str| {
            format!(
                "<ChildItems><{kind} name='CompanyCodes' id='21'>{fields}<ChildItems><LabelDecoration name='TaxCode' id='22'/></ChildItems></{kind}></ChildItems>"
            )
        };
        let main = wrap(&controls(
            "UsualGroup",
            "<Group>Vertical</Group><Representation>None</Representation>",
        ));
        let current = controls(
            "UsualGroup",
            "<Group>Vertical</Group><Representation>None</Representation>",
        );
        let old = controls("Page", "<Group>Horizontal</Group>");
        let borrowed = wrap(&format!(
            "{current}<BaseForm version='2.20'>{old}</BaseForm>"
        ));
        let projected = project(borrowed.as_bytes(), main.as_bytes()).unwrap();
        let expected = wrap(&format!(
            "{current}<BaseForm version='2.20'>{current}</BaseForm>"
        ));
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
        let extra_page_data = borrowed.replace(
            "<Group>Horizontal</Group>",
            "<Group>Horizontal</Group><TitleDataPath>99</TitleDataPath>",
        );
        assert!(project(extra_page_data.as_bytes(), main.as_bytes()).is_none());
    }
}
