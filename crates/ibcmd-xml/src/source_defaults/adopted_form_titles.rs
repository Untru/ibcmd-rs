//! Projects verified main-form translations onto adopted form controls.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::adopted_form_commands::{
    Control, ItemIdentity, controls, form, matching_control, rewrite, snapshot,
};
use super::adopted_form_data_paths::field;
use super::{attr, elements, scalar};
use crate::source_comparison::source_elements_equal;
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const LOCALIZED_NS: &str = "http://v8.1c.ru/8.1/data/core";
const LOCALIZED_PROPERTIES: &[&str] = &[
    "Title",
    "ToolTip",
    "InputHint",
    "WarningOnEdit",
    "FooterText",
    "Format",
    "EditFormat",
    "CollapsedRepresentationTitle",
    "NonselectedPictureText",
];
const ACTIVE_LOCALIZED_PROPERTIES: &[&str] = &[
    "Title",
    "ToolTip",
    "WarningOnEdit",
    "InputHint",
    "Format",
    "EditFormat",
    "CollapsedRepresentationTitle",
];
const EDT_ACTIVE_LOCALIZED_PROPERTIES: &[&str] = &["WarningOnEdit", "CollapsedRepresentationTitle"];

/// The caller has resolved the main form by the exact adopted metadata UUID.
/// Only matching controls can inherit localized properties from that form.
pub fn project_inherited_base_form_titles(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    project_titles(expected, inherited, ACTIVE_LOCALIZED_PROPERTIES, true)
}

/// The EDT translation stage has decided the active form title and control
/// Title, ToolTip, format, InputHint and ChoiceList ownership.
pub(super) fn project_edt_form_titles(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    project_titles(expected, inherited, EDT_ACTIVE_LOCALIZED_PROPERTIES, false)
}

fn project_titles(
    expected: &[u8],
    inherited: &[u8],
    active_localized_properties: &[&str],
    project_legacy_active_captions: bool,
) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let inherited = XmlReader::from_slice(inherited).ok()?;
    let (own, main) = (expected.root(), inherited.root());
    if !form(own) || !form(main) || !has_localized_prefix(own) || !has_localized_prefix(main) {
        return None;
    }
    let base = snapshot(own)??;
    if attr(base, "version") != Some("2.20") {
        return None;
    }
    let own_controls = controls(own)?;
    let base_controls = controls(base)?;
    let main_controls = controls(main)?;
    let mut updates = BTreeMap::new();
    // The exact adopted form UUID also identifies the root caption. The root
    // is not part of ChildItems, so compare its two layouts directly.
    if let Some(property) = inherited_property(base, own, main, "Title", false) {
        updates.insert(base as *const XmlElement, (vec![property], own));
    }
    if project_legacy_active_captions
        && let Some(property) = inherited_active_property(base, own, main, "Title")
    {
        updates.insert(own as *const XmlElement, (vec![property], own));
    }
    for saved in &base_controls {
        if matching_control(&base_controls, saved).is_none() {
            continue;
        }
        let exact =
            matching_control(&own_controls, saved).zip(matching_control(&main_controls, saved));
        let (live, parent, update_active, captions_only) = if let Some((live, parent)) = exact {
            (live.node, parent.node, true, false)
        } else if let (Some(_), Some(live), Some(parent)) = (
            relocated_caption_control(&base_controls, saved),
            relocated_caption_control(&own_controls, saved),
            relocated_caption_control(&main_controls, saved),
        ) {
            (live, parent, false, false)
        } else if !project_legacy_active_captions
            && let (Some(_), Some(live), Some(parent)) = (
                unique_caption_leaf(&base_controls, saved),
                unique_caption_leaf(&own_controls, saved),
                unique_caption_leaf(&main_controls, saved),
            )
        {
            (live, parent, false, true)
        } else {
            if let Some((property, live)) =
                saved_choices_in_added_group(saved, &own_controls, &main_controls)
            {
                updates.insert(saved.node as *const XmlElement, (vec![property], live));
            }
            continue;
        };
        let tooltip =
            matching_extended_tooltips(saved.node, live, parent).filter(|(saved, live, parent)| {
                !captions_only
                    || attr(saved, "id").is_some_and(|id| {
                        id.parse::<i64>().is_ok_and(|id| id > 0)
                            && attr(live, "id") == Some(id)
                            && attr(parent, "id") == Some(id)
                    })
            });
        let layers = std::iter::once((saved.node, live, parent)).chain(tooltip);
        let names = if captions_only {
            &["Title", "ToolTip"][..]
        } else {
            LOCALIZED_PROPERTIES
        };
        for (saved_node, live, parent) in layers {
            let choices = if !captions_only {
                inherited_choice_captions(saved_node, live, parent, ChoiceScope::Saved)
            } else if std::ptr::eq(saved_node, saved.node) {
                saved_choices_in_added_group(saved, &own_controls, &main_controls)
                    .map(|(property, _)| property)
            } else {
                None
            };
            let base_properties: Vec<_> = names
                .iter()
                .filter_map(|name| {
                    inherited_property(saved_node, live, parent, name, captions_only)
                })
                .chain(choices)
                .collect();
            if !base_properties.is_empty() {
                updates.insert(saved_node as *const XmlElement, (base_properties, live));
            }
            if !update_active {
                continue;
            }
            let mut active_properties: Vec<_> = active_localized_properties
                .iter()
                .filter_map(|name| inherited_active_property(saved_node, live, parent, name))
                .collect();
            if project_legacy_active_captions {
                active_properties.extend(inherited_choice_captions(
                    saved_node,
                    live,
                    parent,
                    ChoiceScope::Active,
                ));
            }
            if !active_properties.is_empty() {
                updates.insert(live as *const XmlElement, (active_properties, live));
            }
        }
    }
    if updates.is_empty() {
        return None;
    }
    let root = rewrite(own, &|node, children| {
        if let Some((properties, live)) = updates.get(&(node as *const XmlElement)) {
            for property in properties {
                write_property(children, property, live);
            }
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

/// EDT locates inherited controls by model class and name across the form.
/// Detached saved captions also require the same unambiguous native ID.
fn unique_caption_leaf<'a>(
    controls: &[Control<'a>],
    saved: &Control<'_>,
) -> Option<&'a XmlElement> {
    let identity @ &(_, id, name) = saved.path.last()?;
    let mut candidates = controls.iter().filter(|item| {
        item.path
            .last()
            .is_some_and(|&(_, other_id, other_name)| id == other_id || name == other_name)
    });
    let item = candidates.next()?;
    (candidates.next().is_none() && item.path.last() == Some(identity)).then_some(item.node)
}

fn saved_choices_in_added_group<'a>(
    saved: &Control<'_>,
    own_controls: &[Control<'a>],
    main_controls: &[Control<'_>],
) -> Option<(XmlElement, &'a XmlElement)> {
    let (identity, saved_parents) = saved.path.split_last()?;
    let live = matching_control(own_controls, saved)?.node;
    let candidate = main_controls
        .iter()
        .find(|candidate| candidate.path.last() == Some(identity))?;
    let main = matching_control(main_controls, candidate)?;
    let (_, main_parents) = main.path.split_last()?;
    if saved_parents.len() + 1 != main_parents.len() {
        return None;
    }
    let added_at = saved_parents
        .iter()
        .zip(main_parents)
        .position(|(saved, main)| saved != main)
        .unwrap_or(saved_parents.len());
    if main_parents[added_at].0 != "UsualGroup"
        || saved_parents[added_at..] != main_parents[added_at + 1..]
        || elements(field(saved.node, "ChoiceList")??).count()
            != elements(field(live, "ChoiceList")??).count()
    {
        return None;
    }
    inherited_choice_captions(saved.node, live, main.node, ChoiceScope::Saved)
        .map(|property| (property, live))
}

/// The EDT synchronizer looks up form items by name across the whole form.
/// For detached captions we also require the same physical item identity
/// and recognize only the Pages container and group changes seen on export.
fn relocated_caption_control<'a>(
    controls: &[Control<'a>],
    saved: &Control<'_>,
) -> Option<&'a XmlElement> {
    let (saved_id, saved_parents) = saved.path.split_last()?;
    let mut candidates = controls
        .iter()
        .filter(|item| item.path.last().is_some_and(|id| id.2 == saved_id.2));
    let candidate = candidates.next()?;
    let (id, parents) = candidate.path.split_last()?;
    (candidates.next().is_none()
        && id == saved_id
        && same_caption_containers(parents, saved_parents))
    .then_some(candidate.node)
}

fn same_caption_containers(left: &[ItemIdentity<'_>], right: &[ItemIdentity<'_>]) -> bool {
    let (shorter, longer) = if left.len() <= right.len() {
        (left, right)
    } else {
        (right, left)
    };
    let mut remaining = shorter.iter().peekable();
    for &(kind, id, name) in longer {
        if remaining
            .peek()
            .is_some_and(|&&(other, other_id, other_name)| {
                id == other_id
                    && name == other_name
                    && (kind == other
                        || matches!(
                            (kind, other),
                            ("Page", "UsualGroup") | ("UsualGroup", "Page")
                        ))
            })
        {
            remaining.next();
        } else if kind != "Pages" {
            return false;
        }
    }
    remaining.next().is_none()
}

fn matching_extended_tooltips<'a>(
    saved: &'a XmlElement,
    live: &'a XmlElement,
    parent: &'a XmlElement,
) -> Option<(&'a XmlElement, &'a XmlElement, &'a XmlElement)> {
    let saved = field(saved, "ExtendedTooltip")??;
    let live = field(live, "ExtendedTooltip")??;
    let parent = field(parent, "ExtendedTooltip")??;
    let name = attr(parent, "name")?;
    (attr(saved, "name") == Some(name) && attr(live, "name") == Some(name))
        .then_some((saved, live, parent))
}

#[derive(Clone, Copy)]
enum ChoiceScope {
    Saved,
    Active,
}

/// ChoiceList is one ordered model property. Match all typed values and the
/// active source captions before synchronizing the saved counterpart. Only
/// unchanged active lists inherit translations, by comparing every locale.
fn inherited_choice_captions(
    saved: &XmlElement,
    live: &XmlElement,
    main: &XmlElement,
    target: ChoiceScope,
) -> Option<XmlElement> {
    let saved = field(saved, "ChoiceList")??;
    let live = field(live, "ChoiceList")??;
    let main = field(main, "ChoiceList")??;
    let saved_items: Vec<_> = elements(saved).collect();
    let live_items: Vec<_> = elements(live).collect();
    let main_items: Vec<_> = elements(main).collect();
    if !is_plain_container(saved)
        || !is_plain_container(live)
        || !is_plain_container(main)
        || main_items.len() != live_items.len()
    {
        return None;
    }
    let appended = if saved_items.len() == live_items.len() {
        None
    } else if matches!(target, ChoiceScope::Saved) && saved_items.len() + 1 == live_items.len() {
        let live_tail = *live_items.last()?;
        let main_tail = *main_items.last()?;
        if !is_uncaptioned_enum_choice(main_tail) || !source_elements_equal(live_tail, main_tail) {
            return None;
        }
        Some(live_tail)
    } else {
        return None;
    };
    let mut changes = BTreeMap::new();
    for ((saved, live), main) in saved_items.into_iter().zip(live_items).zip(main_items) {
        let (saved_info, saved_title) = choice_item(saved)?;
        let (live_info, live_title) = choice_item(live)?;
        let (main_info, main_title) = choice_item(main)?;
        if !source_elements_equal(&live_info, &saved_info)
            || !source_elements_equal(&live_info, &main_info)
        {
            return None;
        }
        match (saved_title, live_title, main_title) {
            (None, None, None) => (),
            (Some(saved), Some(live), Some(main)) => {
                let (saved_map, live_map, main_map) = (
                    localized_variants(saved)?,
                    localized_variants(live)?,
                    localized_variants(main)?,
                );
                if matches!(target, ChoiceScope::Saved)
                    && saved_map.is_empty()
                    && live_map.is_empty()
                    && main_map.is_empty()
                {
                    // The native writer emits <Presentation/> for an unlabeled value.
                    continue;
                }
                let main_source = main_map.first()?;
                if !shares_first_translation(&live_map, main_source)
                    || (appended.is_some() && !shares_first_translation(&saved_map, main_source))
                    || (matches!(target, ChoiceScope::Active)
                        && !same_localized_variants(&saved_map, &live_map))
                {
                    return None;
                }
                let (property, variants) = match target {
                    ChoiceScope::Saved => (saved, &saved_map),
                    ChoiceScope::Active => (live, &live_map),
                };
                if let Some(replacement) = merge_translations(property, variants, &main_map) {
                    changes.insert(property as *const XmlElement, replacement);
                }
            }
            _ => return None,
        }
    }
    if changes.is_empty() && appended.is_none() {
        return None;
    }
    let selected = match target {
        ChoiceScope::Saved => saved,
        ChoiceScope::Active => live,
    };
    Some(rewrite(selected, &|parent, children| {
        for (child, original) in children.iter_mut().zip(parent.children()) {
            if let XmlNode::Element(original) = original
                && let Some(replacement) = changes.get(&(original as *const XmlElement))
            {
                *child = XmlNode::Element(replacement.clone());
            }
        }
        if std::ptr::eq(parent, selected)
            && let Some(tail) = appended
        {
            children.push(XmlNode::Element(tail.clone()));
        }
    }))
}

fn is_uncaptioned_enum_choice(item: &XmlElement) -> bool {
    let Some((_, Some(caption))) = choice_item(item) else {
        return false;
    };
    if !localized_variants(caption).is_some_and(|entries| entries.is_empty()) {
        return false;
    }
    let Some(value) = elements(item)
        .find(|child| child.name().raw() == "xr:Value")
        .and_then(|container| field(container, "Value").flatten())
    else {
        return false;
    };
    let [XmlNode::Text(reference)] = value.children() else {
        return false;
    };
    value.attributes().len() == 1
        && attr(value, "xsi:type") == Some("xr:DesignTimeRef")
        && reference
            .value()
            .strip_prefix("Enum.")
            .and_then(|reference| reference.split_once(".EnumValue."))
            .is_some_and(|(kind, value)| !kind.is_empty() && !value.is_empty())
}

pub(super) fn choice_item(item: &XmlElement) -> Option<(XmlElement, Option<&XmlElement>)> {
    if item.name().raw() != "xr:Item" || !is_plain_container(item) {
        return None;
    }
    let value = elements(item).find(|child| child.name().raw() == "xr:Value")?;
    let title = field(value, "Presentation")?;
    let nonlocalized = rewrite(item, &|node, children| {
        if std::ptr::eq(node, value) {
            children.retain(|child| {
                !matches!(child, XmlNode::Element(element) if element.name().raw() == "Presentation")
            });
        }
    });
    Some((nonlocalized, title))
}

fn inherited_active_property(
    saved: &XmlElement,
    live: &XmlElement,
    main: &XmlElement,
    name: &str,
) -> Option<XmlElement> {
    let live_property = field(live, name)??;
    let live_variants = localized_variants(live_property)?;
    let saved_variants = localized_variants(field(saved, name)??)?;
    let mut main_variants = localized_variants(field(main, name)??)?;
    let source = main_variants.first()?;
    if source.text.trim().is_empty()
        || !shares_first_translation(&live_variants, source)
        || !shares_first_translation(&saved_variants, source)
    {
        return None;
    }
    if matches!(
        name,
        "Title" | "InputHint" | "Format" | "EditFormat" | "CollapsedRepresentationTitle"
    ) {
        // EDT tracks a change to the entire localized map. Compare the saved
        // snapshot before it receives translations from the current main form.
        if !same_localized_variants(&live_variants, &saved_variants) {
            return None;
        }
        main_variants.retain(|main| {
            live_variants
                .iter()
                .any(|live| live.language == main.language)
        });
    } else if name == "WarningOnEdit" {
        // The untouched snapshot distinguishes an inherited warning from an
        // extension-specific translation before either layout is rewritten.
        main_variants.retain(|main| {
            live_variants
                .iter()
                .find(|live| live.language == main.language)
                .is_some_and(|live| {
                    saved_variants
                        .iter()
                        .any(|saved| saved.language == live.language && saved.text == live.text)
                })
        });
    }
    merge_translations(live_property, &live_variants, &main_variants)
}

fn inherited_property(
    saved: &XmlElement,
    live: &XmlElement,
    main: &XmlElement,
    name: &str,
    require_current_source: bool,
) -> Option<XmlElement> {
    let main_property = field(main, name)??;
    let kind = saved.name().raw();
    if name == "NonselectedPictureText" && kind != "PictureField" {
        return None;
    }
    let rich_title = name == "Title"
        && matches!(kind, "LabelDecoration" | "ExtendedTooltip")
        && attr(main_property, "formatted") == Some("true");
    let main_variants = localized_variants_with_rich_title(main_property, rich_title)?;
    let source = main_variants.first()?;
    if source.text.trim().is_empty() {
        return None;
    }
    let shares_current_source = || {
        field(live, name)
            .flatten()
            .filter(|property| (attr(property, "formatted") == Some("true")) == rich_title)
            .and_then(|property| localized_variants_with_rich_title(property, rich_title))
            .is_some_and(|variants| shares_first_translation(&variants, source))
    };
    if require_current_source && !shares_current_source() {
        return None;
    }
    let Some(saved_property) = field(saved, name)? else {
        let supported =
            refreshable_saved_caption(name, kind) || (name, kind) == ("Format", "LabelField");
        return (supported && shares_current_source()).then(|| main_property.clone());
    };
    if (attr(saved_property, "formatted") == Some("true")) != rich_title {
        return None;
    }
    let saved_variants = localized_variants_with_rich_title(saved_property, rich_title)?;
    let first_saved = saved_variants.first()?;
    let stale_caption = first_saved.language == source.language
        && !first_saved.text.trim().is_empty()
        && first_saved.text != source.text;
    if shares_first_translation(&saved_variants, source)
        || (stale_caption && refreshable_saved_caption(name, kind) && shares_current_source())
    {
        merge_translations(saved_property, &saved_variants, &main_variants)
    } else {
        None
    }
}

fn refreshable_saved_caption(property: &str, kind: &str) -> bool {
    matches!(
        (property, kind),
        (
            "Title",
            "Button"
                | "ButtonGroup"
                | "CheckBoxField"
                | "ExtendedTooltip"
                | "InputField"
                | "LabelDecoration"
                | "LabelField"
                | "Page"
                | "PictureDecoration"
                | "Popup"
                | "RadioButtonField"
                | "SpreadSheetDocumentField"
                | "UsualGroup"
        ) | (
            "ToolTip",
            "InputField" | "LabelDecoration" | "RadioButtonField" | "UsualGroup"
        ) | ("InputHint", "InputField")
    )
}

struct LocalizedVariant<'a> {
    language: &'a str,
    text: Cow<'a, str>,
    element: &'a XmlElement,
}

fn shares_first_translation(
    variants: &[LocalizedVariant<'_>],
    source: &LocalizedVariant<'_>,
) -> bool {
    variants
        .first()
        .is_some_and(|variant| variant.language == source.language && variant.text == source.text)
}

fn same_localized_variants(left: &[LocalizedVariant<'_>], right: &[LocalizedVariant<'_>]) -> bool {
    left.len() == right.len()
        && left.iter().all(|left| {
            right
                .iter()
                .any(|right| right.language == left.language && right.text == left.text)
        })
}

fn merge_translations(
    saved: &XmlElement,
    saved_variants: &[LocalizedVariant<'_>],
    main_variants: &[LocalizedVariant<'_>],
) -> Option<XmlElement> {
    let mut children = saved.children().to_vec();
    let mut changed = false;
    let items = children
        .iter_mut()
        .filter(|node| matches!(node, XmlNode::Element(_)));
    for (saved_item, saved_variant) in items.zip(saved_variants) {
        if let Some(main_variant) = main_variants
            .iter()
            .find(|main| main.language == saved_variant.language && !main.text.trim().is_empty())
            && main_variant.text != saved_variant.text
        {
            *saved_item = XmlNode::Element(main_variant.element.clone());
            changed = true;
        }
    }
    for main_variant in main_variants
        .iter()
        .filter(|main| !main.text.trim().is_empty())
    {
        if !saved_variants
            .iter()
            .any(|old| old.language == main_variant.language)
        {
            children.push(XmlNode::Element(main_variant.element.clone()));
            changed = true;
        }
    }
    changed.then(|| saved.with_children(children))
}

fn localized_variants(property: &XmlElement) -> Option<Vec<LocalizedVariant<'_>>> {
    localized_variants_with_rich_title(property, false)
}

fn localized_variants_with_rich_title(
    property: &XmlElement,
    allow_rich_title: bool,
) -> Option<Vec<LocalizedVariant<'_>>> {
    let formatted_title = property.name().raw() == "Title"
        && property.attributes().len() == 1
        && (attr(property, "formatted") == Some("false")
            || (allow_rich_title && attr(property, "formatted") == Some("true")))
        && has_only_element_children(property);
    if !is_plain_container(property) && !formatted_title {
        return None;
    }
    let mut languages = BTreeSet::new();
    elements(property)
        .map(|item| {
            if item.name().raw() != "v8:item"
                || !is_plain_container(item)
                || elements(item).count() != 2
            {
                return None;
            }
            let language =
                scalar(item, "v8:lang").filter(|lang| !lang.is_empty() && lang.trim() == *lang)?;
            let content = elements(item).find(|child| child.name().raw() == "v8:content")?;
            let text = localized_text(content)?;
            languages.insert(language).then_some(LocalizedVariant {
                language,
                text,
                element: item,
            })
        })
        .collect()
}

fn localized_text(content: &XmlElement) -> Option<Cow<'_, str>> {
    if !content.attributes().is_empty() {
        return None;
    }
    match content.children() {
        [] => Some(Cow::Borrowed("")),
        [XmlNode::Text(text)] => Some(Cow::Borrowed(text.value())),
        // XML references in formatted captions arrive as separate, decoded
        // text nodes. Compare their text without changing the stored markup.
        children => children
            .iter()
            .map(|child| match child {
                XmlNode::Text(text) => Some(text.value()),
                _ => None,
            })
            .collect::<Option<String>>()
            .map(Cow::Owned),
    }
}

fn is_plain_container(node: &XmlElement) -> bool {
    node.attributes().is_empty() && has_only_element_children(node)
}

fn has_only_element_children(node: &XmlElement) -> bool {
    node.children().iter().all(|child| {
        matches!(child, XmlNode::Element(_))
            || matches!(child, XmlNode::Text(text) if text.value().trim().is_empty())
    })
}

fn has_localized_prefix(root: &XmlElement) -> bool {
    let declaration = |attribute: &crate::Attribute| matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == "v8");
    if !root
        .attributes()
        .iter()
        .any(|attribute| declaration(attribute) && attribute.value() == LOCALIZED_NS)
    {
        return false;
    }
    let mut pending: Vec<_> = elements(root).collect();
    while let Some(node) = pending.pop() {
        if node.attributes().iter().any(declaration) {
            return false;
        }
        pending.extend(elements(node));
    }
    true
}

fn write_property(children: &mut Vec<XmlNode>, property: &XmlElement, live: &XmlElement) {
    let has_tag = |node: &XmlNode, name: &str| matches!(node, XmlNode::Element(element) if element.name().raw() == name);
    let name = property.name().raw();
    if let Some(existing) = children.iter_mut().find(|node| has_tag(node, name)) {
        *existing = XmlNode::Element(property.clone());
        return;
    }
    // The active counterpart supplies the position, not the localized text.
    let offset = elements(live)
        .skip_while(|element| element.name().raw() != name)
        .skip(1)
        .find_map(|following| {
            children
                .iter()
                .position(|node| has_tag(node, following.name().raw()))
        })
        .unwrap_or(children.len());
    children.insert(offset, XmlNode::Element(property.clone()));
}

#[cfg(test)]
#[test]
fn adopts_choice_captions_only_when_every_saved_choice_is_unchanged() {
    let choice = |value: &str, ro: &str| {
        format!(
            r#"<InputField xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xs="http://www.w3.org/2001/XMLSchema"><ChoiceList><xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation><v8:item><v8:lang>en</v8:lang><v8:content>Ready</v8:content></v8:item><v8:item><v8:lang>ro</v8:lang><v8:content>{ro}</v8:content></v8:item></Presentation><Value xsi:type="xs:string">{value}</Value></xr:Value></xr:Item></ChoiceList></InputField>"#,
        )
    };
    let saved = XmlReader::from_slice(choice("ready", "Old caption").as_bytes()).unwrap();
    let current = XmlReader::from_slice(choice("ready", "Main caption").as_bytes()).unwrap();
    let replacement = inherited_choice_captions(
        saved.root(),
        saved.root(),
        current.root(),
        ChoiceScope::Active,
    )
    .unwrap();
    let (value, caption) = choice_item(elements(&replacement).next().unwrap()).unwrap();
    assert!(!elements(&value).any(|part| part.name().raw() == "Presentation"));
    let entries = localized_variants(caption.unwrap()).unwrap();
    assert!(entries.iter().any(|value| value.text == "Main caption"));

    let changed = XmlReader::from_slice(choice("different", "Old caption").as_bytes()).unwrap();
    for target in [ChoiceScope::Active, ChoiceScope::Saved] {
        assert!(
            inherited_choice_captions(saved.root(), changed.root(), current.root(), target)
                .is_none()
        );
    }
    let changed = XmlReader::from_slice(choice("ready", "Own caption").as_bytes()).unwrap();
    assert!(
        inherited_choice_captions(
            saved.root(),
            changed.root(),
            current.root(),
            ChoiceScope::Active
        )
        .is_none()
    );
    let old_source = choice("ready", "Old caption").replace(">Ready<", ">Old source<");
    let old_source = XmlReader::from_slice(old_source.as_bytes()).unwrap();
    let replacement = inherited_choice_captions(
        old_source.root(),
        changed.root(),
        current.root(),
        ChoiceScope::Saved,
    )
    .unwrap();
    assert!(source_elements_equal(
        &replacement,
        field(current.root(), "ChoiceList").unwrap().unwrap()
    ));
}

#[cfg(test)]
#[test]
fn saved_choice_captions_allow_unchanged_explicitly_empty_presentations() {
    let choice_list = |unlabeled_value: &str, translation: &str| {
        format!(
            r#"<InputField xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xs="http://www.w3.org/2001/XMLSchema"><ChoiceList>
              <xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation/><Value xsi:type="xs:decimal">{unlabeled_value}</Value></xr:Value></xr:Item>
              <xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation><v8:item><v8:lang>en</v8:lang><v8:content>Ready</v8:content></v8:item><v8:item><v8:lang>ro</v8:lang><v8:content>{translation}</v8:content></v8:item></Presentation><Value xsi:type="xs:decimal">2</Value></xr:Value></xr:Item>
            </ChoiceList></InputField>"#,
        )
    };
    let saved = XmlReader::from_slice(choice_list("1", "Saved caption").as_bytes()).unwrap();
    let active = XmlReader::from_slice(choice_list("1", "Active caption").as_bytes()).unwrap();
    let main = XmlReader::from_slice(choice_list("1", "Main caption").as_bytes()).unwrap();
    let replacement =
        inherited_choice_captions(saved.root(), active.root(), main.root(), ChoiceScope::Saved)
            .unwrap();
    assert!(source_elements_equal(
        &replacement,
        field(main.root(), "ChoiceList").unwrap().unwrap()
    ));

    let changed = XmlReader::from_slice(choice_list("3", "Active caption").as_bytes()).unwrap();
    assert!(
        inherited_choice_captions(
            saved.root(),
            changed.root(),
            main.root(),
            ChoiceScope::Saved
        )
        .is_none()
    );

    let new_caption = choice_list("1", "Main caption").replace(
        "<Presentation/>",
        "<Presentation><v8:item><v8:lang>en</v8:lang><v8:content>Forbidden</v8:content></v8:item></Presentation>",
    );
    let new_caption = XmlReader::from_slice(new_caption.as_bytes()).unwrap();
    assert!(
        inherited_choice_captions(
            saved.root(),
            active.root(),
            new_caption.root(),
            ChoiceScope::Saved
        )
        .is_none()
    );
}

#[cfg(test)]
mod tests {
    use super::project_inherited_base_form_titles as project;
    use crate::equal_ignoring_source_formatting;

    fn title(values: &[(&str, &str)]) -> String {
        localized("Title", values)
    }

    fn localized(name: &str, values: &[(&str, &str)]) -> String {
        let mut property = format!("<{name}>");
        for (lang, text) in values {
            property.push_str(&format!(
                "<v8:item><v8:lang>{lang}</v8:lang><v8:content>{text}</v8:content></v8:item>"
            ));
        }
        property.push_str(&format!("</{name}>"));
        property
    }

    fn layout(tag: &str, title: &str) -> String {
        format!(
            "<ChildItems><UsualGroup name='Actions' id='4'><ChildItems><{tag} name='Probe' id='7'><DefaultItem>true</DefaultItem>{title}<ExtendedTooltip name='ProbeHelp' id='8'/></{tag}></ChildItems></UsualGroup></ChildItems>"
        )
    }

    fn form(active: &str, base: Option<&str>) -> String {
        let base = base.map_or_else(String::new, |base| {
            format!("<BaseForm version='2.20'>{base}</BaseForm>")
        });
        format!(
            "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:v8='http://v8.1c.ru/8.1/data/core' version='2.20'>{active}{base}</Form>"
        )
    }

    fn choice_form(active: &str, saved: Option<&str>) -> String {
        form(active, saved).replacen(
            "version='2.20'",
            "xmlns:xr='http://v8.1c.ru/8.3/xcf/readable' xmlns:xsi='http://www.w3.org/2001/XMLSchema-instance' xmlns:xs='http://www.w3.org/2001/XMLSchema' version='2.20'",
            1,
        )
    }

    #[test]
    fn edt_refreshes_an_uncaptioned_enum_appended_to_a_saved_choice_list() {
        let choice = |value: &str, caption: &str| {
            format!(
                r#"<xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue">{caption}<Value xsi:type="xr:DesignTimeRef">Enum.Operation.EnumValue.{value}</Value></xr:Value></xr:Item>"#,
            )
        };
        let choices =
            |values: &str| layout("InputField", &format!("<ChoiceList>{values}</ChoiceList>"));
        let first = choice("Invoice", "<Presentation/>");
        let tail = choice("TransferOfTitle", "<Presentation/>");
        let saved = choices(&first);
        let current = choices(&format!("{first}{tail}"));
        let source = choice_form(&current, Some(&saved));
        let main = choice_form(&current, None);
        let expected = choice_form(&current, Some(&current));
        let result = super::project_edt_form_titles(source.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &result,
            expected.as_bytes()
        ));

        let locally_changed = choices(&format!("{first}{}", choice("Other", "<Presentation/>")));
        let captioned = choices(&format!(
            "{first}{}",
            choice(
                "TransferOfTitle",
                &localized("Presentation", &[("en", "Transfer")])
            )
        ));
        let reordered = choices(&format!("{tail}{first}"));
        for (active, main) in [
            (&locally_changed, &current),
            (&captioned, &captioned),
            (&reordered, &reordered),
        ] {
            let source = choice_form(active, Some(&saved));
            let main = choice_form(main, None);
            assert!(super::project_edt_form_titles(source.as_bytes(), main.as_bytes()).is_none());
        }
    }

    #[test]
    fn edt_refreshes_only_the_saved_choices_below_a_group_added_in_main() {
        let choices = |label: &str, value: &str| {
            let title = localized("Title", &[("en", label)]);
            let presentation = localized("Presentation", &[("en", label)]);
            layout(
                "RadioButtonField",
                &format!(
                    r#"{title}<ChoiceList><xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue">{presentation}<Value xsi:type="xs:decimal">{value}</Value></xr:Value></xr:Item></ChoiceList>"#,
                ),
            )
        };
        let saved = choices("Old option", "1");
        let active = choices("Current option", "1");
        let added_group = |current: &str| {
            format!(
                "<ChildItems><UsualGroup name='Added' id='21'>{current}</UsualGroup></ChildItems>"
            )
        };
        let source = choice_form(&active, Some(&saved));
        let main = choice_form(&added_group(&active), None);
        let expected_saved = active.replacen(
            &localized("Title", &[("en", "Current option")]),
            &localized("Title", &[("en", "Old option")]),
            1,
        );
        let expected = choice_form(&active, Some(&expected_saved));
        let result = super::project_edt_form_titles(source.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &result,
            expected.as_bytes()
        ));

        let changed_value = choices("Current option", "2");
        let changed_id = active.replace("id='7'", "id='9'");
        let changed_parent = active.replace("name='Actions'", "name='Other'");
        for different in [&changed_value, &changed_id, &changed_parent] {
            let main = choice_form(&added_group(different), None);
            assert!(super::project_edt_form_titles(source.as_bytes(), main.as_bytes()).is_none());
        }
        let duplicate = format!(
            "<ChildItems><UsualGroup name='Added' id='21'>{active}</UsualGroup><UsualGroup name='Duplicate' id='22'>{active}</UsualGroup></ChildItems>"
        );
        let main = choice_form(&duplicate, None);
        assert!(super::project_edt_form_titles(source.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn edt_build_retains_the_active_captions_selected_before_compilation() {
        let properties = |translation: &str| {
            let mut properties = ["Title", "ToolTip", "Format", "InputHint", "EditFormat"]
                .into_iter()
                .map(|name| localized(name, &[("en", name), ("ro", translation)]))
                .collect::<String>();
            let caption = localized("Presentation", &[("en", "Ready"), ("ro", translation)]);
            properties.push_str(&format!(
                r#"<ChoiceList><xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue">{caption}<Value xsi:type="xs:string">ready</Value></xr:Value></xr:Item></ChoiceList>"#,
            ));
            layout("InputField", &properties)
        };
        // The two dictionaries can produce the same string after the raw
        // source comparison has identified an authored active override.
        let flattened = properties("Extension caption");
        let current = properties("Main caption");
        let extension_root_title = title(&[("en", "Settings"), ("ro", "Extension title")]);
        let main_root_title = title(&[("en", "Settings"), ("ro", "Main title")]);
        let extension = format!("{extension_root_title}{flattened}");
        let main_layout = format!("{main_root_title}{current}");
        let source = choice_form(&extension, Some(&extension));
        let main = choice_form(&main_layout, None);
        let expected = choice_form(&extension, Some(&main_layout));
        let built = super::super::project_adopted_form_inheritance(
            source.as_bytes(),
            main.as_bytes(),
            true,
        )
        .unwrap();
        assert!(equal_ignoring_source_formatting(
            &built,
            expected.as_bytes()
        ));

        let legacy = project(source.as_bytes(), main.as_bytes()).unwrap();
        let expected = choice_form(&main_layout, Some(&main_layout));
        assert!(equal_ignoring_source_formatting(
            &legacy,
            expected.as_bytes()
        ));
    }

    #[test]
    fn inherits_the_root_title_in_both_layouts_until_the_active_title_is_changed() {
        let old_title = title(&[("en", "Settings"), ("ro", "Titlu vechi")]);
        let main_title = title(&[("en", "Settings"), ("ro", "Setări")]);
        let override_title = title(&[("en", "Settings"), ("ro", "Acces local")]);
        let main = form(&main_title, None);
        let own = form(&old_title, Some(&old_title));
        let expected = form(&main_title, Some(&main_title));
        let projected = project(own.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));

        let own = form(&override_title, Some(&old_title));
        let expected = form(&override_title, Some(&main_title));
        let projected = project(own.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
    }

    #[test]
    fn refreshes_a_saved_caption_under_an_added_pages_container() {
        let group = |kind: &str, caption: &str| {
            format!(
                "<{kind} name='Codes' id='41'><ChildItems><InputField name='Code' id='869'>{caption}</InputField></ChildItems></{kind}>"
            )
        };
        let wrapped = |group: &str| {
            format!(
                "<ChildItems><Page name='General' id='594'><ChildItems><Pages name='MainCodes' id='210'><ChildItems>{group}</ChildItems></Pages></ChildItems></Page></ChildItems>"
            )
        };
        let main_title = title(&[("en", "Code"), ("ro", "Cod fiscal")]);
        let old_title = title(&[("en", "Code"), ("ro", "Cod companie")]);
        let main = form(
            &format!(
                "<ChildItems><Page name='General' id='594'><ChildItems>{}</ChildItems></Page></ChildItems>",
                group("UsualGroup", &main_title)
            ),
            None,
        );
        let active = wrapped(&group("UsualGroup", &old_title));
        let saved = wrapped(&group("Page", &old_title));
        let source = form(&active, Some(&saved));
        let expected = form(&active, Some(&wrapped(&group("Page", &main_title))));
        let output = project(source.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &output,
            expected.as_bytes()
        ));

        let duplicate = main.replacen(
            "<ChildItems>",
            "<ChildItems><InputField name='Code' id='99'/>",
            1,
        );
        for different in [
            duplicate,
            main.replace("id='869'", "id='870'"),
            main.replace("id='41'", "id='42'"),
            main.replace("name='General'", "name='Other'"),
        ] {
            assert!(project(source.as_bytes(), different.as_bytes()).is_none());
        }
    }

    #[test]
    fn edt_refreshes_only_saved_captions_of_a_uniquely_relocated_control() {
        let control = |parent: &str, id: i64, translation: &str| {
            let title = title(&[("en", "Item code"), ("ro", translation)]);
            let tooltip = localized("ToolTip", &[("en", "Enter the code"), ("ro", translation)]);
            let footer = localized("FooterText", &[("en", "Code footer"), ("ro", parent)]);
            format!(
                "<ChildItems><UsualGroup name='{parent}' id='{id}'><ChildItems><InputField name='Code' id='51'>{title}{tooltip}{footer}</InputField></ChildItems></UsualGroup></ChildItems>"
            )
        };
        let saved = control("SnapshotGroup", 1, "Snapshot translation");
        let live = control("ActiveGroup", 2, "Extension translation");
        let parent = control("MainGroup", 3, "Main translation");
        let source = form(&live, Some(&saved));
        let main = form(&parent, None);
        let expected_saved = control("SnapshotGroup", 1, "Main translation");
        let expected = form(&live, Some(&expected_saved));
        let result = super::project_edt_form_titles(source.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &result,
            expected.as_bytes()
        ));
        assert!(project(source.as_bytes(), main.as_bytes()).is_none());

        let same_name = main.replacen(
            "<ChildItems>",
            "<ChildItems><InputField name='Code' id='52'/>",
            1,
        );
        let same_id = main.replacen(
            "<ChildItems>",
            "<ChildItems><InputField name='Other' id='51'/>",
            1,
        );
        for different in [
            same_name,
            same_id,
            main.replace("id='51'", "id='52'"),
            main.replace("InputField", "LabelField"),
            main.replace("Item code", "Main code")
                .replace("Enter the code", "Enter a different code"),
        ] {
            assert!(
                super::project_edt_form_titles(source.as_bytes(), different.as_bytes()).is_none()
            );
        }
    }

    #[test]
    fn edt_refreshes_a_stale_group_caption_after_restoring_the_native_group_kind() {
        let group = |kind, properties: &str, title: &str| {
            format!(
                "<ChildItems><{kind} name='Export' id='63'>{title}{properties}</{kind}></ChildItems>"
            )
        };
        let old_caption = title(&[("en", "Send"), ("ro", "Trimite")]);
        let live_caption = title(&[("en", "Export"), ("ro", "Export local")]);
        let main_caption = title(&[("en", "Export"), ("ro", "Export din configuratie")]);
        let saved = group(
            "Popup",
            "<Picture/><Representation>Picture</Representation>",
            &old_caption,
        );
        let live = group("ButtonGroup", "", &live_caption);
        let main_layout = group("ButtonGroup", "", &main_caption);
        let source = form(&live, Some(&saved));
        let main = form(&main_layout, None);
        let expected = form(&live, Some(&main_layout));
        let result = super::super::project_adopted_form_inheritance(
            source.as_bytes(),
            main.as_bytes(),
            true,
        )
        .unwrap();
        assert!(equal_ignoring_source_formatting(
            &result,
            expected.as_bytes()
        ));
    }

    #[test]
    fn refreshes_the_saved_empty_picture_caption() {
        let old = localized(
            "NonselectedPictureText",
            &[("en", "Attach"), ("ro", "Adaugă")],
        );
        let new = localized(
            "NonselectedPictureText",
            &[("en", "Attach"), ("ro", "Atașează")],
        );
        let active = layout("PictureField", &old);
        let main = form(&layout("PictureField", &new), None);
        let first = form(&active, Some(&active));
        let expected = form(&active, Some(&layout("PictureField", &new)));
        let projected = project(first.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
    }

    #[test]
    fn stale_title_and_its_translations_come_from_main() {
        let main_title = title(&[("de", "Rechnung"), ("ro", "Factură")]);
        let main = form(&layout("InputField", &main_title), None);
        let active = layout(
            "InputField",
            &title(&[("de", "Rechnung"), ("ro", "Factură locală")]),
        );
        let expected = form(&active, Some(&layout("InputField", &main_title)));
        for snapshot_title in [
            title(&[("de", "Dokument")]),
            title(&[("de", "Dokument"), ("ro", "Dokument")]),
            title(&[("de", "Dokument"), ("ro", "Document")]),
        ] {
            let own = form(&active, Some(&layout("InputField", &snapshot_title)));
            let completed = project(own.as_bytes(), main.as_bytes()).unwrap();
            assert!(equal_ignoring_source_formatting(
                &completed,
                expected.as_bytes()
            ));
            assert!(project(&completed, main.as_bytes()).is_none());
        }
        for snapshot_title in [
            title(&[("de", "Dokument"), ("de", "Dokument")]),
            title(&[("ro", "Dokument")]),
        ] {
            let own = form(&active, Some(&layout("InputField", &snapshot_title)));
            assert!(project(own.as_bytes(), main.as_bytes()).is_none());
        }
    }

    #[test]
    fn matching_snapshot_source_inherits_only_available_main_translations() {
        let active_values = [("de", "Eigene Rechnung"), ("ro", "Text din extensie")];
        let main_values = [
            ("de", "Rechnung"),
            ("ro", "Factură"),
            ("ru", ""),
            ("it", "Fattura"),
        ];
        let saved_values = [
            ("de", "Rechnung"),
            ("ro", "Document"),
            ("ru", "Счёт"),
            ("pl", "Dokument"),
        ];
        let expected_values = [
            ("de", "Rechnung"),
            ("ro", "Factură"),
            ("ru", "Счёт"),
            ("pl", "Dokument"),
            ("it", "Fattura"),
        ];
        let properties = [
            "Title",
            "ToolTip",
            "InputHint",
            "WarningOnEdit",
            "FooterText",
            "Format",
            "EditFormat",
        ];
        let fields = |values: &[(&str, &str)]| {
            properties
                .iter()
                .map(|name| localized(name, values))
                .collect::<String>()
        };
        let active = layout("InputField", &fields(&active_values));
        let main = form(&layout("InputField", &fields(&main_values)), None);
        let saved = fields(&saved_values) + "<DataPath>Object.Snapshot</DataPath>";
        let own = form(&active, Some(&layout("InputField", &saved)));
        let completed = project(own.as_bytes(), main.as_bytes()).unwrap();
        let expected = fields(&expected_values) + "<DataPath>Object.Snapshot</DataPath>";
        let expected = form(&active, Some(&layout("InputField", &expected)));
        assert!(equal_ignoring_source_formatting(
            &completed,
            expected.as_bytes()
        ));
        assert!(project(&completed, main.as_bytes()).is_none());

        let saved = localized("ToolTip", &[("de", "Eigener Inhalt"), ("ro", "Document")]);
        let mismatched = form(
            &layout("InputField", &localized("ToolTip", &active_values)),
            Some(&layout("InputField", &saved)),
        );
        assert!(project(mismatched.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn active_tooltip_and_warning_follow_only_the_verified_inheritance_rules() {
        let active_title = title(&[("de", "Rechnung"), ("ro", "Titlu local")]);
        let saved_title = title(&[("de", "Rechnung"), ("ro", "Titlu salvat")]);
        let main_title = title(&[("de", "Rechnung"), ("ro", "Titlu principal")]);
        let active_tip = localized(
            "ToolTip",
            &[
                ("de", "Hinweis"),
                ("ro", "Indiciu local"),
                ("pl", "Wskazówka"),
            ],
        );
        let saved_tip = localized("ToolTip", &[("de", "Hinweis"), ("ro", "Indiciu vechi")]);
        let main_tip = localized(
            "ToolTip",
            &[
                ("de", "Hinweis"),
                ("ro", "Indiciu principal"),
                ("pl", ""),
                ("it", "Suggerimento"),
            ],
        );
        let active_warning = localized(
            "WarningOnEdit",
            &[
                ("de", "Änderung bestätigen"),
                ("ro", "Confirmați modificarea"),
                ("ru", "Сообщение расширения"),
                ("pl", "Potwierdź zmianę"),
            ],
        );
        let saved_warning = localized(
            "WarningOnEdit",
            &[
                ("de", "Änderung bestätigen"),
                ("ro", "Confirmați modificarea"),
                ("ru", "Старое сообщение"),
                ("pl", "Potwierdź zmianę"),
            ],
        );
        let main_warning = localized(
            "WarningOnEdit",
            &[
                ("de", "Änderung bestätigen"),
                ("ro", "Salvați modificarea"),
                ("ru", "Сохраните изменение"),
                ("it", "Salva la modifica"),
            ],
        );
        let active = layout(
            "InputField",
            &(active_title.clone() + &active_tip + &active_warning),
        );
        let saved = layout("InputField", &(saved_title + &saved_tip + &saved_warning));
        let main = form(
            &layout(
                "InputField",
                &(main_title.clone() + &main_tip + &main_warning),
            ),
            None,
        );
        let own = form(&active, Some(&saved));
        let completed = project(own.as_bytes(), main.as_bytes()).unwrap();

        let expected_active_tip = localized(
            "ToolTip",
            &[
                ("de", "Hinweis"),
                ("ro", "Indiciu principal"),
                ("pl", "Wskazówka"),
                ("it", "Suggerimento"),
            ],
        );
        let expected_active_warning =
            active_warning.replace("Confirmați modificarea", "Salvați modificarea");
        let expected_active = layout(
            "InputField",
            &(active_title + &expected_active_tip + &expected_active_warning),
        );
        let expected_saved_tip = localized(
            "ToolTip",
            &[
                ("de", "Hinweis"),
                ("ro", "Indiciu principal"),
                ("it", "Suggerimento"),
            ],
        );
        let expected_saved_warning = localized(
            "WarningOnEdit",
            &[
                ("de", "Änderung bestätigen"),
                ("ro", "Salvați modificarea"),
                ("ru", "Сохраните изменение"),
                ("pl", "Potwierdź zmianę"),
                ("it", "Salva la modifica"),
            ],
        );
        let expected_saved = layout(
            "InputField",
            &(main_title + &expected_saved_tip + &expected_saved_warning),
        );
        let expected = form(&expected_active, Some(&expected_saved));
        assert!(equal_ignoring_source_formatting(
            &completed,
            expected.as_bytes()
        ));
        assert!(project(&completed, main.as_bytes()).is_none());
    }

    #[test]
    fn active_title_inherits_if_the_entire_saved_translation_map_matches() {
        let active = layout(
            "InputField",
            &title(&[("de", "Rechnung"), ("ro", "Document"), ("ru", "Счёт")]),
        );
        let saved_title = title(&[("de", "Rechnung"), ("ru", "Счёт"), ("ro", "Document")]);
        let main_title = title(&[
            ("de", "Rechnung"),
            ("ro", "Factură"),
            ("ru", "Инвойс"),
            ("it", "Fattura"),
        ]);
        let main = form(&layout("InputField", &main_title), None);
        let own = form(&active, Some(&layout("InputField", &saved_title)));
        let completed = project(own.as_bytes(), main.as_bytes()).unwrap();
        let updated_active = layout(
            "InputField",
            &title(&[("de", "Rechnung"), ("ro", "Factură"), ("ru", "Инвойс")]),
        );
        let updated_snapshot = layout(
            "InputField",
            &title(&[
                ("de", "Rechnung"),
                ("ru", "Инвойс"),
                ("ro", "Factură"),
                ("it", "Fattura"),
            ]),
        );
        let expected = form(&updated_active, Some(&updated_snapshot));
        assert!(equal_ignoring_source_formatting(
            &completed,
            expected.as_bytes()
        ));

        // A different Romanian variant marks the whole active property as
        // changed, even though its Russian variant equals the saved one.
        let distinct_saved_title = saved_title.replace("Document", "Factură locală");
        let own = form(&active, Some(&layout("InputField", &distinct_saved_title)));
        let completed = project(own.as_bytes(), main.as_bytes()).unwrap();
        let expected = form(&active, Some(&updated_snapshot));
        assert!(equal_ignoring_source_formatting(
            &completed,
            expected.as_bytes()
        ));
    }

    #[test]
    fn active_tooltip_requires_the_same_source_in_all_three_controls() {
        let main_tip = localized("ToolTip", &[("de", "Hinweis"), ("ro", "Indiciu principal")]);
        let saved_tip = localized("ToolTip", &[("de", "Hinweis"), ("ro", "Indiciu vechi")]);
        let active_tip = localized(
            "ToolTip",
            &[("de", "Eigener Hinweis"), ("ro", "Indiciu local")],
        );
        let main = form(&layout("InputField", &main_tip), None);
        let active = layout("InputField", &active_tip);
        let saved = layout("InputField", &saved_tip);
        let own = form(&active, Some(&saved));
        let completed = project(own.as_bytes(), main.as_bytes()).unwrap();
        let expected = form(&active, Some(&layout("InputField", &main_tip)));
        assert!(equal_ignoring_source_formatting(
            &completed,
            expected.as_bytes()
        ));

        let matching_active = layout(
            "InputField",
            &active_tip.replace("Eigener Hinweis", "Hinweis"),
        );
        let missing_saved_tip = form(&matching_active, Some(&layout("InputField", "")));
        let mismatched_saved = form(
            &matching_active,
            Some(&layout(
                "InputField",
                &saved_tip.replace("Hinweis", "Alter Hinweis"),
            )),
        );
        let expected = form(&matching_active, Some(&layout("InputField", &main_tip)));
        for authored in [missing_saved_tip, mismatched_saved] {
            let completed = project(authored.as_bytes(), main.as_bytes()).unwrap();
            assert!(equal_ignoring_source_formatting(
                &completed,
                expected.as_bytes()
            ));
        }
    }

    #[test]
    fn restores_a_missing_saved_label_format_from_its_current_main_counterpart() {
        let active_value = localized("Format", &[("en", "NZ=0.00"), ("ro", "NZ=0.00")]);
        let main_value = localized("Format", &[("en", "NZ=0.00"), ("ro", "NZ=0,00")]);
        let active = layout("LabelField", &active_value);
        let main = form(&layout("LabelField", &main_value), None);
        let expected = form(&active, Some(&layout("LabelField", &main_value)));
        let own = form(&active, Some(&layout("LabelField", "")));
        let projected = project(own.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
        let unrelated = own.replacen("NZ=0.00", "NZ=1.00", 1);
        assert!(project(unrelated.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn preserves_the_formatted_title_kind_when_localizing_a_saved_decoration() {
        let rich_title = |ro: &str| {
            title(&[("en", "&lt;link Details&gt;Open&lt;/&gt;"), ("ro", ro)]).replacen(
                "<Title>",
                "<Title formatted='true'>",
                1,
            )
        };
        let authored = rich_title("&lt;link Details&gt;Vezi&lt;/&gt;");
        let current = rich_title("&lt;link Details&gt;Arată&lt;/&gt;");
        let active = layout("LabelDecoration", &authored);
        let main = form(&layout("LabelDecoration", &current), None);
        let own = form(&active, Some(&layout("LabelDecoration", &authored)));
        let expected = form(&active, Some(&layout("LabelDecoration", &current)));
        let projected = project(own.as_bytes(), main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));

        let plain_main = main.replace("formatted='true'", "formatted='false'");
        assert!(project(own.as_bytes(), plain_main.as_bytes()).is_none());
        let foreign_content = current.replace("&lt;link Details&gt;", "<link>");
        let foreign_content = foreign_content.replace("&lt;/&gt;", "</link>");
        let foreign_main = form(&layout("LabelDecoration", &foreign_content), None);
        assert!(project(own.as_bytes(), foreign_main.as_bytes()).is_none());
        let numeric_main = main.replace("&lt;", "&#60;").replace("&gt;", "&#62;");
        let projected = project(own.as_bytes(), numeric_main.as_bytes()).unwrap();
        assert!(equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
    }

    #[test]
    fn missing_snapshot_title_requires_first_locale_and_exact_button_identity() {
        let main_title = title(&[("de", "Öffnen"), ("ro", "Deschide")]);
        let active_title = title(&[("de", "Öffnen"), ("ro", "Deschide local")]);
        let main = form(&layout("Button", &main_title), None);
        let own = form(
            &layout("Button", &active_title),
            Some(&layout("Button", "")),
        );
        let completed = project(own.as_bytes(), main.as_bytes()).unwrap();
        let expected = form(
            &layout("Button", &active_title),
            Some(&layout("Button", &main_title)),
        );
        assert!(equal_ignoring_source_formatting(
            &completed,
            expected.as_bytes()
        ));
        let reversed = title(&[("ro", "Deschide"), ("de", "Öffnen")]);
        for changed in [
            own.replace(&active_title, &reversed),
            own.replacen("Öffnen", "Bearbeiten", 1),
            own.replacen("id='7'", "id='9'", 1),
            own.replacen("id='4'", "id='6'", 1),
            own.replacen("name='Probe'", "name='Different'", 1),
            own.replacen("<Button ", "<InputField ", 1)
                .replacen("</Button>", "</InputField>", 1),
            own.replacen("<BaseForm ", "<BaseForm xmlns:v8='urn:other' ", 1),
            own.replace("<BaseForm version='2.20'>", "<BaseForm version='2.21'>"),
        ] {
            assert!(project(changed.as_bytes(), main.as_bytes()).is_none());
        }
        let blank = form(
            &layout("Button", &active_title),
            Some(&layout("Button", "<Title/>")),
        );
        assert!(project(blank.as_bytes(), main.as_bytes()).is_none());
    }
}
