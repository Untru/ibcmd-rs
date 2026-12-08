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
    let control_ids = saved_controls
        .iter()
        .filter_map(|control| attr(control.node, "id"));
    let tooltip_ids = saved_controls
        .iter()
        .filter_map(|control| attr(field(control.node, "ExtendedTooltip")??, "id"));
    let mut saved_ids: BTreeSet<_> = control_ids
        .chain(tooltip_ids)
        .filter_map(|id| id.parse::<i64>().ok())
        .collect();
    for saved in &saved_controls {
        let Some(active) = unique_counterpart(&own_controls, saved) else {
            continue;
        };
        let Some(main) = unique_counterpart(&main_controls, saved) else {
            continue;
        };
        let &(_, saved_id, _) = saved.path.last()?;
        let &(_, active_id, _) = active.path.last()?;
        if active.path != main.path || saved_id <= 0 || active_id <= 0 || active_id >= 1_000_000 {
            continue;
        }
        let properties: Vec<_> = LAYOUT_PROPERTIES
            .iter()
            .filter_map(|&key| {
                let previous = scalar_property(saved.node, key)?;
                let current = scalar_property(active.node, key)?;
                (previous != current && scalar_property(main.node, key)? == current)
                    .then_some((key, field(active.node, key)?))
            })
            .collect();
        if !properties.is_empty() {
            layouts.insert(saved.node as *const XmlElement, (main.node, properties));
        }
        if let Some(identity) =
            refreshed_identity(saved.node, active.node, main.node, &mut saved_ids)
        {
            identities.insert(saved.node as *const XmlElement, identity);
        }
        // ExtendedTooltip is contained by its visual item in EDT. Refresh a
        // service ID only with matching identities from both current models.
        if let (Some(Some(saved)), Some(Some(active)), Some(Some(main))) = (
            field(saved.node, "ExtendedTooltip"),
            field(active.node, "ExtendedTooltip"),
            field(main.node, "ExtendedTooltip"),
        ) && let Some(identity) = refreshed_identity(saved, active, main, &mut saved_ids)
        {
            identities.insert(saved as *const XmlElement, identity);
        }
    }
    if layouts.is_empty() && identities.is_empty() {
        return None;
    }
    let projected_base = rewrite(base, &|node, children| {
        for (child, original) in children.iter_mut().zip(node.children()) {
            let (XmlNode::Element(element), XmlNode::Element(original)) = (child, original) else {
                continue;
            };
            if let Some(active) = identities.get(&(original as *const XmlElement)) {
                *element = XmlElement::with_parts(
                    element.name().clone(),
                    active.attributes().to_vec(),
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

fn refreshed_identity<'a>(
    saved: &XmlElement,
    active: &'a XmlElement,
    main: &XmlElement,
    occupied: &mut BTreeSet<i64>,
) -> Option<&'a XmlElement> {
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
    .then_some(active)
}

fn unique_counterpart<'a, 'xml>(
    controls: &'a [Control<'xml>],
    saved: &Control<'_>,
) -> Option<&'a Control<'xml>> {
    let &(kind, _, name) = saved.path.last()?;
    let mut matches = controls.iter().filter(|other| {
        other
            .path
            .last()
            .is_some_and(|(_, _, other_name)| *other_name == name)
    });
    let current = matches.next()?;
    (matches.next().is_none()
        && current.path.last()?.0 == kind
        && current.path.len() == saved.path.len()
        && current.path.iter().zip(&saved.path).all(
            |(&(current_kind, _, current_name), &(saved_kind, _, saved_name))| {
                current_kind == saved_kind && current_name == saved_name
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
}
