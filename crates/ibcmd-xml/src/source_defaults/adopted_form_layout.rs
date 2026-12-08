//! Refresh model-backed layout properties of a detached adopted form.
use std::collections::BTreeMap;

use super::adopted_form_commands::{Control, controls, form, rewrite, snapshot};
use super::adopted_form_data_paths::field;
use super::{attr, elements, namespace, scalar};
use crate::{
    AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter, source_elements_equal,
};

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
        "UsualGroup" => &[
            "Group",
            "Representation",
            "EnableContentChange",
            "TitleFont",
        ],
        "Table" => &["AutoAddIncomplete", "AutoInsertNewRow"],
        "InputField" => &[
            "TitleHeight",
            "DropListButton",
            "ChoiceButton",
            "ChoiceButtonRepresentation",
            "EditTextUpdate",
            "TitleLocation",
            "ChoiceParameters",
        ],
        "LabelDecoration" => &["TextColor"],
        "PictureField" => &["ValuesPicture"],
        "Button" => &["LocationInCommandBar"],
        _ => &[],
    }
}

/// The EDT synchronization computer refreshes automatic BaseForm features
/// from the current main form. Resolve the unique model identity and refresh
/// only properties shared by the two current layouts.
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
    let mut identity_moves = BTreeMap::new();
    let mut group_types = BTreeMap::new();
    if scalar(own, "UseForFoldersAndItems") == Some("Items") {
        let properties = shared_layout(base, own, main, std::iter::once("UseForFoldersAndItems"));
        if !properties.is_empty() {
            layouts.insert(base as *const XmlElement, (main, properties));
        }
    }
    for saved in &saved_controls {
        let Some(active) = unique_counterpart(&own_controls, saved) else {
            continue;
        };
        let Some(main) = matching_main_form_item(&main_controls, active) else {
            continue;
        };
        let &(_, saved_id, _) = saved.path.last()?;
        let &(kind, _, _) = active.path.last()?;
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
        let popup_properties = if saved.node.name().raw() == "Popup" && kind == "ButtonGroup" {
            // EDT emits these variants from the same FormGroup model. The
            // popup-only picture and representation belong to the old extInfo.
            if !elements(saved.node).all(|node| {
                matches!(
                    node.name().raw(),
                    "Enabled"
                        | "Visible"
                        | "Title"
                        | "ToolTip"
                        | "Picture"
                        | "Representation"
                        | "ExtendedTooltip"
                        | "ChildItems"
                )
            }) || [active.node, main.node].into_iter().any(|item| {
                !matches!(field(item, "Picture"), Some(None))
                    || !matches!(field(item, "Representation"), Some(None))
            }) {
                continue;
            }
            group_types.insert(saved.node as *const XmlElement, active.node.name());
            &["Picture", "Representation"][..]
        } else {
            &[][..]
        };
        let properties = shared_layout(
            saved.node,
            active.node,
            main.node,
            LAYOUT_PROPERTIES
                .iter()
                .chain(item_layout_properties(kind))
                .chain(popup_properties)
                .copied(),
        );
        if !properties.is_empty() {
            layouts.insert(saved.node as *const XmlElement, (main.node, properties));
        }
        if let Some(identity_move) = refreshed_identity(saved.node, active.node, main.node) {
            identity_moves.insert(std::ptr::from_ref(saved.node), identity_move);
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
            if let Some(identity_move) = refreshed_identity(saved, active, main) {
                identity_moves.insert(std::ptr::from_ref(saved), identity_move);
            }
            let properties = shared_layout(saved, active, main, LAYOUT_PROPERTIES.iter().copied());
            if !properties.is_empty() {
                layouts.insert(saved as *const XmlElement, (main, properties));
            }
        }
    }
    if !identity_moves.is_empty() {
        reject_conflicting_identity_moves(&saved_visual_identities(base), &mut identity_moves);
    }
    if layouts.is_empty() && identity_moves.is_empty() && group_types.is_empty() {
        return None;
    }
    let projected_base = rewrite(base, &|node, children| {
        for (child, original) in children.iter_mut().zip(node.children()) {
            let (XmlNode::Element(element), XmlNode::Element(original)) = (child, original) else {
                continue;
            };
            let item = original as *const XmlElement;
            let identity = identity_moves.get(&item).map(|change| change.active);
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
        let previous = field(saved, key)?;
        let current = field(active, key)?;
        let inherited = field(main, key)?;
        let equivalent = |first, second| match (first, second) {
            (Some(first), Some(second)) => source_elements_equal(first, second),
            (None, None) => true,
            _ => false,
        };
        (!equivalent(previous, current) && equivalent(inherited, current)).then_some((key, current))
    })
    .collect()
}

struct IdentityMove<'a> {
    active: &'a XmlElement,
    id: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisualService {
    ContextMenu,
    ExtendedTooltip,
}

struct VisualIdentity<'a> {
    node: &'a XmlElement,
    id: i64,
    service: Option<VisualService>,
}

fn saved_visual_identities(base: &XmlElement) -> Vec<VisualIdentity<'_>> {
    // The visual tree also contains table/PDF additions and their services,
    // which the normal control matcher does not visit. Count any occupied
    // slot in those visual branches. Root Attributes and Commands use their
    // own ID spaces and never enter this walk.
    let mut pending: Vec<_> = elements(base)
        .filter(|node| {
            matches!(
                node.name().local(),
                "ChildItems"
                    | "AutoCommandBar"
                    | "ContextMenu"
                    | "ExtendedTooltip"
                    | "SearchStringAddition"
                    | "ViewStatusAddition"
                    | "SearchControlAddition"
            )
        })
        .map(|node| (node, true))
        .collect();
    let mut identities = Vec::new();
    while let Some((node, native_parent)) = pending.pop() {
        let native = native_parent && node.name().prefix().is_none() && namespace(node).is_none();
        if let Some(id) = attr(node, "id").and_then(|value| value.parse::<i64>().ok()) {
            let service = match (native, node.name().raw()) {
                (true, "ContextMenu") => Some(VisualService::ContextMenu),
                (true, "ExtendedTooltip") => Some(VisualService::ExtendedTooltip),
                _ => None,
            };
            identities.push(VisualIdentity { node, id, service });
        }
        pending.extend(elements(node).map(|child| (child, native)));
    }
    identities
}

fn refreshed_identity<'a>(
    saved: &XmlElement,
    active: &'a XmlElement,
    main: &XmlElement,
) -> Option<IdentityMove<'a>> {
    let proposed = attr(active, "id")?;
    let proposed_id = proposed.parse::<i64>().ok()?;
    let saved_id = attr(saved, "id")?.parse::<i64>().ok()?;
    let name = attr(main, "name")?;
    let identity_only = |element: &XmlElement| {
        element.attributes().iter().all(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if matches!(name.raw(), "id" | "name"))
        })
    };
    (attr(main, "id") == Some(proposed)
        && saved_id != proposed_id
        && attr(saved, "name") == Some(name)
        && attr(active, "name") == Some(name)
        && (1..1_000_000).contains(&proposed_id)
        && (1..1_000_000).contains(&saved_id)
        && identity_only(saved)
        && identity_only(active))
    .then_some(IdentityMove {
        active,
        id: proposed_id,
    })
}

fn reject_conflicting_identity_moves(
    saved: &[VisualIdentity<'_>],
    moves: &mut BTreeMap<*const XmlElement, IdentityMove<'_>>,
) {
    // Evaluate the final occupancy together. If a move fails, its old slot
    // stays occupied and may block other moves that relied on it being vacated.
    while !moves.is_empty() {
        let mut occupancy = BTreeMap::<_, Vec<_>>::new();
        for identity in saved {
            let key = std::ptr::from_ref(identity.node);
            let final_id = moves.get(&key).map_or(identity.id, |change| change.id);
            occupancy.entry(final_id).or_default().push(identity);
        }
        let before = moves.len();
        moves.retain(|node, change| {
            let Some(occupants) = occupancy.get(&change.id) else {
                return false;
            };
            match occupants.as_slice() {
                [only] => std::ptr::from_ref(only.node) == *node,
                [left, right] => {
                    (std::ptr::from_ref(left.node) == *node
                        || std::ptr::from_ref(right.node) == *node)
                        && matches!(
                            (left.service, right.service),
                            (
                                Some(VisualService::ContextMenu),
                                Some(VisualService::ExtendedTooltip)
                            ) | (
                                Some(VisualService::ExtendedTooltip),
                                Some(VisualService::ContextMenu)
                            )
                        )
                }
                _ => false,
            }
        });
        if moves.len() == before {
            break;
        }
    }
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
    let &(saved_kind, saved_id, _) = saved.path.last()?;
    let &(active_kind, active_id, _) = current.path.last()?;
    let same_model_type = saved_kind == active_kind
        || matches!(
            (saved_kind, active_kind),
            ("Page", "UsualGroup") | ("Popup", "ButtonGroup")
        );
    let same_hierarchy = saved_kind == active_kind
        && current.path.len() == saved.path.len()
        && current.path.iter().zip(&saved.path).all(
            |(&(current_kind, _, current_name), &(saved_kind, _, saved_name))| {
                current_name == saved_name && current_kind == saved_kind
            },
        );
    (matches.next().is_none() && same_model_type && (saved_id == active_id || same_hierarchy))
        .then_some(current)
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
    fn refreshes_simultaneous_id_chains_and_swaps_without_taking_blocked_slots() {
        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let layout = |items: &[(&str, i32)]| {
            let fields: String = items
                .iter()
                .map(|(name, id)| format!("<InputField name='{name}' id='{id}'/>"))
                .collect();
            format!("<ChildItems>{fields}</ChildItems>")
        };
        for (before, active, native) in [
            (
                &[("A", 1), ("B", 2), ("C", 3)][..],
                &[("A", 2), ("B", 3), ("C", 4)][..],
                &[("A", 2), ("B", 3), ("C", 4)][..],
            ),
            (
                &[("A", 1), ("B", 2)][..],
                &[("A", 2), ("B", 1)][..],
                &[("A", 2), ("B", 1)][..],
            ),
            (
                &[("A", 1), ("B", 2), ("Owned", 3), ("C", 5)][..],
                &[("A", 2), ("B", 3), ("C", 6)][..],
                &[("A", 1), ("B", 2), ("Owned", 3), ("C", 6)][..],
            ),
        ] {
            let active = layout(active);
            let main = wrap(&active);
            let form = |snapshot| {
                wrap(&format!(
                    "{active}<BaseForm version='2.20'>{snapshot}</BaseForm>"
                ))
            };
            let projected = project(form(layout(before)).as_bytes(), main.as_bytes()).unwrap();
            assert!(crate::equal_ignoring_source_formatting(
                &projected,
                form(layout(native)).as_bytes()
            ));
        }
    }

    #[test]
    fn saved_additions_and_nested_services_keep_their_visual_ids() {
        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let layout = |first, second, free, host, addition: &str| {
            format!(
                "<ChildItems><InputField name='A' id='{first}'/><InputField name='B' id='{second}'/><InputField name='Free' id='{free}'/><{host} name='Results' id='30'>{addition}</{host}></ChildItems><Attributes><Attribute name='Value' id='32'/></Attributes><Commands><Command name='Run' id='32'/></Commands>"
            )
        };
        for (host, old, current) in [
            (
                "Table",
                "<SearchStringAddition name='Search' id='12'/>",
                "<SearchStringAddition name='Search' id='10'/>",
            ),
            (
                "Table",
                "<SearchControlAddition name='Search' id='10'><ContextMenu name='Menu' id='12'/></SearchControlAddition>",
                "<SearchControlAddition name='Search' id='10'><ContextMenu name='Menu' id='13'/></SearchControlAddition>",
            ),
            (
                "PDFDocumentField",
                "<ViewStatusAddition name='Status' id='10'><ExtendedTooltip name='Tip' id='12'/></ViewStatusAddition>",
                "<ViewStatusAddition name='Status' id='10'><ExtendedTooltip name='Tip' id='13'/></ViewStatusAddition>",
            ),
            (
                "Table",
                "<ViewStatusAddition name='Status' id='10'><ChildItems><Button name='More' id='12'/></ChildItems></ViewStatusAddition>",
                "<ViewStatusAddition name='Status' id='10'><ChildItems><Button name='More' id='13'/></ChildItems></ViewStatusAddition>",
            ),
        ] {
            let active = layout(12, 11, 32, host, current);
            let snapshot = layout(11, 9, 31, host, old);
            let form = |snapshot: &str| {
                wrap(&format!(
                    "{active}<BaseForm version='2.20'>{snapshot}</BaseForm>"
                ))
            };
            let projected = project(form(&snapshot).as_bytes(), wrap(&active).as_bytes()).unwrap();
            let expected = form(&layout(11, 9, 32, host, old));
            assert!(crate::equal_ignoring_source_formatting(
                &projected,
                expected.as_bytes()
            ));
        }
    }

    #[test]
    fn allows_only_the_native_context_menu_and_tooltip_pair_to_share_an_id() {
        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let layout = |first_tip, menu, second_tip| {
            format!(
                "<ChildItems><InputField name='A' id='1'><ExtendedTooltip name='HelpA' id='{first_tip}'/></InputField><InputField name='B' id='2'><ContextMenu name='MenuB' id='{menu}'/><ExtendedTooltip name='HelpB' id='{second_tip}'/></InputField></ChildItems>"
            )
        };
        let before = layout(11, 22, 12);
        let active = layout(12, 12, 14);
        let form = |current: &str, saved: &str| {
            wrap(&format!(
                "{current}<BaseForm version='2.20'>{saved}</BaseForm>"
            ))
        };
        let projected =
            project(form(&active, &before).as_bytes(), wrap(&active).as_bytes()).unwrap();
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            form(&active, &active).as_bytes()
        ));

        let before = layout(11, 22, 14);
        let conflicting = layout(12, 22, 12);
        assert!(
            project(
                form(&conflicting, &before).as_bytes(),
                wrap(&conflicting).as_bytes()
            )
            .is_none()
        );
    }

    #[test]
    fn refreshes_typed_options_of_a_moved_inherited_group_and_field() {
        let wrap = |body: &str| {
            format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">{body}</Form>"#)
        };
        let field = "<PictureField name='Scope' id='25'/>";
        let button = "<ChildItems><Button name='Use' id='22'/></ChildItems>";
        let current = format!("<ButtonGroup name='Tools' id='21'>{button}</ButtonGroup>{field}");
        let saved = format!(
            "<Popup name='Tools' id='21'><Picture/><Representation>Picture</Representation>{button}</Popup><PictureField name='Scope' id='25'><ValuesPicture/></PictureField>"
        );
        let grouped = |name: &str, child: &str| {
            format!(
                "<ChildItems><UsualGroup name='{name}' id='40'><ChildItems>{child}</ChildItems></UsualGroup></ChildItems>"
            )
        };
        let active = grouped("Current", &current);
        let expected_snapshot = grouped("Snapshot", &current);
        let borrowed = wrap(&format!(
            "{active}<BaseForm version='2.20'>{}</BaseForm>",
            grouped("Snapshot", &saved)
        ));
        let main = wrap(&grouped("Current", &current));
        let expected = wrap(&format!(
            "{active}<BaseForm version='2.20'>{expected_snapshot}</BaseForm>"
        ));
        let result = project(borrowed.as_bytes(), main.as_bytes()).unwrap();
        assert!(crate::equal_ignoring_source_formatting(
            &result,
            expected.as_bytes()
        ));

        let override_main = wrap(&grouped(
            "Current",
            &current.replace(
                field,
                "<PictureField name='Scope' id='25'><ValuesPicture/></PictureField>",
            ),
        ));
        let result = project(borrowed.as_bytes(), override_main.as_bytes()).unwrap();
        let expected = expected.replace(
            &expected_snapshot,
            &expected_snapshot.replace(
                field,
                "<PictureField name='Scope' id='25'><ValuesPicture/></PictureField>",
            ),
        );
        assert!(crate::equal_ignoring_source_formatting(
            &result,
            expected.as_bytes()
        ));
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
