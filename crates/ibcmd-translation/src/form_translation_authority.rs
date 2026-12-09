//! Chooses translations of adopted EDT form properties before dictionary edits.

use crate::inventory::{
    EdtFormProperty, NamespaceScope, SourceFallbacks, children, edt_form_nested_properties,
    leaf_text,
};
use crate::{Inventory, PreviewEntry, PreviewOptions, PreviewStatus};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_edt::TranslationSourceFormat;
use ibcmd_xml::source_elements_equal;
use ibcmd_xml::source_tree::SourceTree;
use ibcmd_xml::{AttributeKind, XmlDocument, XmlElement, XmlNode, XmlReader};
use std::collections::BTreeMap;

const FORM_NS: &str = "http://g5.1c.ru/v8/dt/form";
const METADATA_NS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass";
const CORE_NS: &str = "http://g5.1c.ru/v8/dt/mcore";
const ROOT_TITLE: &str = "Title";

#[derive(Clone, Default)]
struct Localized {
    values: BTreeMap<String, String>,
    order: Vec<String>,
}

impl PartialEq for Localized {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values
    }
}

impl Eq for Localized {}

impl std::ops::Index<&str> for Localized {
    type Output = String;

    fn index(&self, key: &str) -> &Self::Output {
        &self.values[key]
    }
}

impl Localized {
    fn new() -> Self {
        Self::default()
    }

    fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    fn len(&self) -> usize {
        self.values.len()
    }

    fn get(&self, key: &str) -> Option<&String> {
        self.values.get(key)
    }

    fn contains_key(&self, key: &str) -> bool {
        self.values.contains_key(key)
    }

    fn insert(&mut self, key: String, value: String) -> Option<String> {
        let previous = self.values.insert(key.clone(), value);
        if previous.is_none() {
            self.order.push(key);
        }
        previous
    }

    fn remove(&mut self, key: &str) -> Option<String> {
        let removed = self.values.remove(key);
        if removed.is_some() {
            self.order.retain(|item| item != key);
        }
        removed
    }

    fn keys(&self) -> std::collections::btree_map::Keys<'_, String, String> {
        self.values.keys()
    }

    fn values(&self) -> std::collections::btree_map::Values<'_, String, String> {
        self.values.values()
    }

    fn iter(&self) -> std::collections::btree_map::Iter<'_, String, String> {
        self.values.iter()
    }

    fn order(&self) -> &[String] {
        &self.order
    }
}

type Authority = BTreeMap<String, InheritedProperty>;
pub(super) type InheritedOrders = BTreeMap<(String, String), Vec<String>>;
type CaptionEdits<'a> = BTreeMap<&'a str, Vec<(&'a str, Option<&'a str>)>>;
type PlannedCaptions<'a> = BTreeMap<&'a str, CaptionEdits<'a>>;

struct InheritedProperty {
    values: Localized,
    update_saved: bool,
}

pub(super) fn apply(
    active: &SourceTree,
    main: &SourceTree,
    options: &PreviewOptions<'_>,
    inventory: &mut Inventory,
    source_fallbacks: &mut SourceFallbacks,
) -> InheritedOrders {
    if options.format != TranslationSourceFormat::Edt {
        return InheritedOrders::new();
    }
    let source_language = options.source_language.to_ascii_lowercase();
    let mut plans = BTreeMap::<String, Option<Authority>>::new();
    {
        // Both counterparts must be evaluated with the original Language Tool
        // plans, before any inventory row acquires the owning form's value.
        let captions = planned_captions(&inventory.entries);
        for (directory, _) in inventory
            .entries
            .iter()
            .filter(|entry| eligible(entry))
            .filter_map(|entry| form_location(&entry.location.source_path))
        {
            plans.entry(directory.to_owned()).or_insert_with(|| {
                form_authority(active, main, directory, &source_language, &captions)
            });
        }
    }
    let mut inherited_orders = InheritedOrders::new();
    for entry in inventory.entries.iter_mut().filter(|entry| eligible(entry)) {
        let (Some(key), Some(language)) = (&entry.location.key, &entry.target_language) else {
            continue;
        };
        let Some((directory, saved)) = form_location(&entry.location.source_path) else {
            continue;
        };
        let Some(property) = plans
            .get(directory)
            .and_then(Option::as_ref)
            .and_then(|plan| plan.get(key))
            .filter(|property| !saved || property.update_saved)
        else {
            continue;
        };
        let Some(value) = property
            .values
            .get(language)
            .filter(|value| !value.trim().is_empty())
        else {
            continue;
        };
        entry.status = if entry.previous.as_ref() == Some(value) {
            PreviewStatus::Unchanged
        } else {
            PreviewStatus::Translated
        };
        entry.value = Some(value.clone());
        entry.dictionary.clear();
        entry.detail = Some("translation inherited from the owning EDT form".into());
        source_fallbacks.remove(&(
            entry.location.source_path.clone(),
            key.clone(),
            language.clone(),
        ));
        inherited_orders
            .entry((entry.location.source_path.clone(), key.clone()))
            .or_insert_with(|| {
                property
                    .values
                    .order()
                    .iter()
                    .map(|code| code.to_ascii_lowercase())
                    .collect()
            });
    }
    inherited_orders
}

fn form_location(source: &str) -> Option<(&str, bool)> {
    let directory = source.strip_suffix("/Form.form")?;
    Some(
        directory
            .strip_suffix("/BaseForm")
            .map_or((directory, false), |active| (active, true)),
    )
}

fn requires_matching_caption_plans(key: &str) -> bool {
    key == ROOT_TITLE || (key.starts_with("Item.") && key.ends_with(".Title"))
}

fn is_choice_caption(key: &str) -> bool {
    key.starts_with("Item.") && key.contains(".ChoiceList.") && key.ends_with(".Presentation")
}

fn eligible(entry: &PreviewEntry) -> bool {
    entry.location.key.as_deref().is_some_and(|key| {
        is_choice_caption(key)
            || requires_matching_caption_plans(key)
            || key.strip_prefix("Item.").is_some_and(|key| {
                key.rsplit_once('.').is_some_and(|(_, property)| {
                    matches!(property, "ToolTip" | "Format" | "InputHint" | "EditFormat")
                })
            })
    }) && matches!(
        entry.status,
        PreviewStatus::Translated
            | PreviewStatus::Cleared
            | PreviewStatus::Unchanged
            | PreviewStatus::Missing
            | PreviewStatus::Empty
    )
}

fn planned_captions(entries: &[PreviewEntry]) -> PlannedCaptions<'_> {
    let mut result = PlannedCaptions::new();
    for entry in entries {
        let (Some(key), Some(language)) = (
            entry.location.key.as_deref(),
            entry.target_language.as_deref(),
        ) else {
            continue;
        };
        let value = if is_choice_caption(key) {
            match entry.status {
                PreviewStatus::Translated | PreviewStatus::Unchanged
                    if !entry.dictionary.is_empty() =>
                {
                    entry.value.as_deref()
                }
                _ => None,
            }
        } else if requires_matching_caption_plans(key) {
            match entry.status {
                PreviewStatus::Translated => entry.value.as_deref(),
                PreviewStatus::Cleared => None,
                _ => continue,
            }
        } else {
            continue;
        };
        result
            .entry(&entry.location.source_path)
            .or_default()
            .entry(key)
            .or_default()
            .push((language, value));
    }
    result
}

fn form_authority(
    extension: &SourceTree,
    main: &SourceTree,
    directory: &str,
    source_language: &str,
    captions: &PlannedCaptions<'_>,
) -> Option<Authority> {
    let parts: Vec<_> = directory.split('/').collect();
    let (descriptor, name, nested) = match parts.as_slice() {
        ["src", "CommonForms", name] => (format!("{directory}/{name}.mdo"), *name, false),
        ["src", collection, owner, "Forms", name] => {
            (format!("src/{collection}/{owner}/{owner}.mdo"), *name, true)
        }
        _ => return None,
    };
    let own_descriptor = read(extension, &descriptor)?;
    let base_descriptor = read(main, &descriptor)?;
    let own_form = descriptor_form(own_descriptor.root(), name, nested)?;
    let base_form = descriptor_form(base_descriptor.root(), name, nested)?;
    if text(own_form, "objectBelonging")?.as_deref() != Some("Adopted")
        || text(one_child(own_form, "extension")?, "form")?.as_deref() != Some("Extended")
        || attribute(base_form, "extendedConfigurationObject").is_some()
    {
        return None;
    }
    let inherited = ObjectUuid::parse(attribute(own_form, "extendedConfigurationObject")?).ok()?;
    let actual = ObjectUuid::parse(attribute(base_form, "uuid")?).ok()?;
    let own_id = ObjectUuid::parse(attribute(own_form, "uuid")?).ok()?;
    if inherited != actual || inherited == own_id || inherited.as_bytes() == &[0; 16] {
        return None;
    }

    let active_path = format!("{directory}/Form.form");
    let active = read(extension, &active_path)?;
    let saved_path = format!("{directory}/BaseForm/Form.form");
    let saved = read(extension, &saved_path)?;
    let translated_main = read(main, &active_path)?;
    property_authority(
        active.root(),
        saved.root(),
        translated_main.root(),
        source_language,
        captions.get(active_path.as_str()),
        captions.get(saved_path.as_str()),
    )
}

fn descriptor_form<'a>(root: &'a XmlElement, name: &str, nested: bool) -> Option<&'a XmlElement> {
    let scope = NamespaceScope::default().with_element(root);
    if !scope.matches(root, Some(METADATA_NS)) {
        return None;
    }
    if !nested {
        return (root.name().local() == "CommonForm"
            && text(root, "name")?.as_deref() == Some(name))
        .then_some(root);
    }
    let mut forms = children(root).filter(|form| {
        form.name().raw() == "forms"
            && scope.matches(form, None)
            && text(form, "name").flatten().as_deref() == Some(name)
    });
    let found = forms.next()?;
    forms.next().is_none().then_some(found)
}

fn read(tree: &SourceTree, path: &str) -> Option<XmlDocument> {
    let index = tree
        .entries()
        .binary_search_by(|entry| entry.path().as_str().cmp(path))
        .ok()?;
    XmlReader::from_slice(tree.entries()[index].bytes()).ok()
}

fn attribute<'a>(element: &'a XmlElement, name: &str) -> Option<&'a str> {
    let mut values = element
        .attributes()
        .iter()
        .filter(|attribute| matches!(attribute.kind(), AttributeKind::Ordinary(key) if key.raw() == name))
        .map(|attribute| attribute.value());
    let value = values.next()?;
    values.next().is_none().then_some(value)
}

fn one_child<'a>(element: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    let mut values = children(element).filter(|child| child.name().local() == name);
    let value = values.next()?;
    (value.name().raw() == name && values.next().is_none()).then_some(value)
}

fn text(element: &XmlElement, name: &str) -> Option<Option<String>> {
    match one_child(element, name) {
        Some(child) => Some(Some(leaf_text(child).ok()?)),
        None if children(element).all(|child| child.name().local() != name) => Some(None),
        None => None,
    }
}

struct Choice {
    key: Option<String>,
    typed_payload: XmlElement,
    captions: Localized,
    enum_reference: bool,
}

struct ChoiceList {
    id: u32,
    field_kind: String,
    radio_path: Option<Vec<ItemIdentity>>,
    choices: Vec<Choice>,
}

#[derive(Clone, Eq, PartialEq)]
struct ItemIdentity {
    model_class: &'static str,
    kind: Option<String>,
    id: u32,
    name: String,
}

struct SimpleProperty {
    path: Vec<ItemIdentity>,
    values: Localized,
    formatted: Option<String>,
}

#[derive(Default)]
struct FormProperties {
    choices: BTreeMap<String, ChoiceList>,
    simple: BTreeMap<String, SimpleProperty>,
}

fn property_authority(
    active: &XmlElement,
    saved: &XmlElement,
    main: &XmlElement,
    source_language: &str,
    active_edits: Option<&CaptionEdits<'_>>,
    saved_edits: Option<&CaptionEdits<'_>>,
) -> Option<Authority> {
    let active = form_properties(active)?;
    let saved = form_properties(saved)?;
    let main = form_properties(main)?;
    let mut authority = Authority::new();
    for (key, active) in active.simple {
        if let (Some(saved), Some(main)) = (saved.simple.get(&key), main.simple.get(&key))
            && !active.values.is_empty()
            && (active.values == saved.values
                || stale_source_property(&key, &active, saved, main, source_language))
            && active.formatted == saved.formatted
            && active.formatted == main.formatted
            && same_source(&active.values, &main.values, source_language)
            // FormObjectCounterpartComparer ignores TooltipContainer.toolTip
            // when detecting changes. Raw authored overrides still belong to the extension.
            && (!requires_matching_caption_plans(&key)
                || same_planned_caption(&active.values, active_edits, saved_edits, &key))
        {
            let same_saved_path = active.path == saved.path;
            let update_saved = same_saved_path
                && key.ends_with(".EditFormat")
                && input_field_in_added_main_groups(&active.path, &main.path);
            // EDT locates inherited captions by form-wide model identity,
            // even if the control's containers have moved between forms.
            let title = requires_matching_caption_plans(&key);
            let moved_caption = (title || key.ends_with(".ToolTip"))
                && caption_counterparts(&active.path, &saved.path, &main.path, title);
            if (same_saved_path && active.path == main.path) || update_saved || moved_caption {
                authority.insert(
                    key,
                    InheritedProperty {
                        values: main.values.clone(),
                        update_saved,
                    },
                );
            }
        }
    }
    for (name, active) in active.choices {
        let (Some(saved), Some(main)) = (saved.choices.get(&name), main.choices.get(&name)) else {
            continue;
        };
        let choices = active.choices.iter().zip(&saved.choices).zip(&main.choices);
        let refresh_stale_caption = stale_enum_choice_caption(
            &active,
            saved,
            main,
            source_language,
            active_edits,
            saved_edits,
        );
        if active.id != saved.id
            || active.id != main.id
            || active.field_kind != saved.field_kind
            || active.field_kind != main.field_kind
            || active.choices.len() != saved.choices.len()
            || active.choices.len() != main.choices.len()
            || !choices.clone().all(|((active, saved), main)| {
                source_elements_equal(&active.typed_payload, &saved.typed_payload)
                    && source_elements_equal(&active.typed_payload, &main.typed_payload)
                    && (active.captions == saved.captions || refresh_stale_caption)
                    && same_source(&active.captions, &main.captions, source_language)
            })
        {
            continue;
        }
        for ((active, _), main) in choices {
            if let Some(key) = &active.key {
                authority.insert(
                    key.clone(),
                    InheritedProperty {
                        values: main.captions.clone(),
                        update_saved: false,
                    },
                );
            }
        }
    }
    Some(authority)
}

fn caption_counterparts(
    active: &[ItemIdentity],
    saved: &[ItemIdentity],
    main: &[ItemIdentity],
    title: bool,
) -> bool {
    let Some(((control, parents), (old, old_parents))) =
        active.split_last().zip(saved.split_last())
    else {
        return false;
    };
    main.last() == Some(control)
        && (old == control
            || (title
                && control.model_class == "FormGroup"
                && control.kind.as_deref() == Some("UsualGroup")
                && control.model_class == old.model_class
                && control.kind == old.kind
                && control.name == old.name
                && parents == old_parents))
}

fn stale_source_property(
    key: &str,
    active: &SimpleProperty,
    saved: &SimpleProperty,
    main: &SimpleProperty,
    source_language: &str,
) -> bool {
    if active.path != saved.path || active.path != main.path || active.values.len() != 1 {
        return false;
    }
    let source_only = saved.values.len() == 1 && saved.values.contains_key(source_language);
    let kind = active.path.last().and_then(|item| item.kind.as_deref());
    match (key.rsplit_once('.').map(|(_, field)| field), kind) {
        // FormObjectCounterpartComparer excludes direct ToolTip. The two
        // typed ExtInfo maps are synchronized as contained references.
        (Some("ToolTip"), _) => saved.values.is_empty() || source_only,
        (Some("InputHint"), Some("InputField")) => source_only,
        (Some("Format"), Some("LabelField")) => saved.values.is_empty(),
        _ => false,
    }
}

/// When only the saved source caption of a single radio choice is stale, the
/// owning radio field can supply the current translations for the same enum.
fn stale_enum_choice_caption(
    active: &ChoiceList,
    saved: &ChoiceList,
    main: &ChoiceList,
    source_language: &str,
    active_edits: Option<&CaptionEdits<'_>>,
    saved_edits: Option<&CaptionEdits<'_>>,
) -> bool {
    let ([active_choice], [saved_choice], [main_choice]) = (
        active.choices.as_slice(),
        saved.choices.as_slice(),
        main.choices.as_slice(),
    ) else {
        return false;
    };
    let Some(key) = active_choice.key.as_deref() else {
        return false;
    };
    if active.radio_path.is_none()
        || active.radio_path != saved.radio_path
        || active.radio_path != main.radio_path
        || ![active_choice, saved_choice, main_choice]
            .iter()
            .all(|choice| choice.enum_reference)
        || active_choice.captions.len() != 1
        || saved_choice.captions.len() != 1
        || !saved_choice
            .captions
            .get(source_language)
            .is_some_and(|source| {
                !source.trim().is_empty()
                    && active_choice.captions.get(source_language) != Some(source)
            })
    {
        return false;
    }
    let Some((active, saved)) = active_edits
        .and_then(|edits| edits.get(key))
        .zip(saved_edits.and_then(|edits| edits.get(key)))
    else {
        return false;
    };
    let active_targets = active
        .iter()
        .filter(|(language, _)| !language.eq_ignore_ascii_case(source_language));
    let saved_targets = saved
        .iter()
        .filter(|(language, _)| !language.eq_ignore_ascii_case(source_language));
    active_targets.clone().next().is_some()
        && active_targets
            .clone()
            .all(|(_, value)| value.is_some_and(|value| !value.trim().is_empty()))
        && active_targets.eq(saved_targets)
}

/// EDT matches a form item by model class and name across the whole form.
/// For a moved edit format also retain the exact identity and parent chain,
/// allowing a contiguous run of new usual groups in the main form.
fn input_field_in_added_main_groups(active: &[ItemIdentity], main: &[ItemIdentity]) -> bool {
    let Some(added) = main
        .len()
        .checked_sub(active.len())
        .filter(|count| *count > 0)
    else {
        return false;
    };
    if !active.last().is_some_and(|field| {
        field.model_class == "FormField" && field.kind.as_deref() == Some("InputField")
    }) {
        return false;
    }
    let Some(start) = active
        .iter()
        .zip(main)
        .position(|(active, main)| active != main)
    else {
        return false;
    };
    let groups = &main[start..start + added];
    active[start..] == main[start + added..]
        && groups.iter().enumerate().all(|(index, group)| {
            group.model_class == "FormGroup"
                && group.kind.as_deref() == Some("UsualGroup")
                && active
                    .iter()
                    .chain(&groups[..index])
                    .all(|known| known.id != group.id && known.name != group.name)
        })
}

fn same_planned_caption(
    raw: &Localized,
    active: Option<&CaptionEdits<'_>>,
    saved: Option<&CaptionEdits<'_>>,
    key: &str,
) -> bool {
    let edits = |plan: Option<&CaptionEdits<'_>>| {
        localized_after_edits(
            raw,
            plan.and_then(|plan| plan.get(key))
                .map(Vec::as_slice)
                .unwrap_or_default(),
        )
    };
    edits(active)
        .zip(edits(saved))
        .is_some_and(|(active, saved)| {
            // EDT ExtensionEqualityHelper compares equally sized maps by
            // checking each active key and each active value independently
            // against the saved map. A repeated value can match another locale.
            active.len() == saved.len()
                && active.iter().all(|(language, value)| {
                    saved.contains_key(language) && saved.values().any(|saved| saved == value)
                })
        })
}

fn localized_after_edits(raw: &Localized, edits: &[(&str, Option<&str>)]) -> Option<Localized> {
    let mut result = raw.clone();
    for &(language, value) in edits {
        let mut matching = result
            .keys()
            .filter(|key| key.trim().eq_ignore_ascii_case(language));
        let key = matching
            .next()
            .map_or_else(|| language.to_owned(), |key| key.clone());
        if matching.next().is_some() {
            return None;
        }
        if let Some(value) = value {
            result.insert(key, value.to_owned());
        } else {
            result.remove(&key);
        }
    }
    Some(result)
}

fn same_source(active: &Localized, main: &Localized, source_language: &str) -> bool {
    (active.is_empty() && main.is_empty())
        || active.get(source_language).is_some_and(|source| {
            !source.trim().is_empty() && main.get(source_language) == Some(source)
        })
}

fn form_properties(root: &XmlElement) -> Option<FormProperties> {
    let scope = NamespaceScope::default().with_element(root);
    if root.name().local() != "Form" || !scope.matches(root, Some(FORM_NS)) {
        return None;
    }
    let root_title = localized_pairs(root, &scope, "title");
    let mut keys = BTreeMap::new();
    let mut simple = BTreeMap::<_, Vec<_>>::new();
    for property in edt_form_nested_properties(root).ok()? {
        let parent = std::ptr::from_ref(property.parent);
        match property.tag {
            "presentation" if property.key.contains(".ChoiceList.") => {
                keys.insert(parent, property.key);
            }
            "format" | "inputHint" | "editFormat" => {
                simple.entry(parent).or_default().push(property);
            }
            _ => (),
        }
    }
    let mut items: Vec<(_, _, Option<Vec<ItemIdentity>>)> = vec![(root, scope, Some(Vec::new()))];
    let mut occurrences = BTreeMap::<String, usize>::new();
    let mut found = FormProperties::default();
    while let Some((item, scope, path)) = items.pop() {
        let path = if item.name().raw() == "items" {
            path.and_then(|mut path| {
                path.push(item_identity(item, &scope)?);
                Some(path)
            })
        } else {
            path
        };
        items.extend(
            children(item)
                .filter(|child| child.name().raw() == "items" && scope.matches(child, None))
                .map(|child| (child, scope.with_element(child), path.clone())),
        );
        if item.name().raw() == "items" || std::ptr::eq(item, root) {
            for tag in ["autoCommandBar", "contextMenu"] {
                if let Some(container) = one_child(item, tag)
                    && scope.matches(container, None)
                    && let Some(path) = &path
                    && let Some(identity) = menu_identity(container, path.is_empty())
                {
                    let mut menu_path = path.clone();
                    menu_path.push(identity);
                    items.push((container, scope.with_element(container), Some(menu_path)));
                }
            }
        }
        if item.name().raw() != "items" {
            continue;
        }
        let Some(Some(name)) = text(item, "name") else {
            continue;
        };
        *occurrences.entry(name.clone()).or_default() += 1;
        if scope.has_type(item, FORM_NS, "FormField")
            && let Some(list) = choice_list(item, &scope, &keys, path.as_deref())
        {
            found.choices.insert(name, list);
        }
        let Some(path) = path else {
            continue;
        };
        insert_captions(&mut found.simple, item, &scope, &path, true);
        if let Some(tooltip) = one_child(item, "extendedTooltip")
            && scope.matches(tooltip, None)
            && let Some(identity) = tooltip_identity(tooltip)
        {
            *occurrences.entry(identity.name.clone()).or_default() += 1;
            let mut tooltip_path = path.clone();
            tooltip_path.push(identity);
            insert_captions(
                &mut found.simple,
                tooltip,
                &scope.with_element(tooltip),
                &tooltip_path,
                false,
            );
        }
        if let Some(ext_info) = one_child(item, "extInfo") {
            for property in simple
                .get(&std::ptr::from_ref(ext_info))
                .into_iter()
                .flatten()
            {
                if let Some(values) = simple_values(property, &path) {
                    found.simple.insert(
                        property.key.clone(),
                        SimpleProperty {
                            path: path.clone(),
                            values,
                            formatted: None,
                        },
                    );
                }
            }
            if let Some(field) = path.last()
                && field.model_class == "FormField"
                && field.kind.as_deref() == Some("LabelField")
                && scope.matches(ext_info, None)
                && scope
                    .with_element(ext_info)
                    .has_type(ext_info, FORM_NS, "LabelFieldExtInfo")
                && children(ext_info).all(|child| child.name().local() != "format")
            {
                found.simple.insert(
                    format!("Item.{}.Format", field.name),
                    SimpleProperty {
                        path: path.clone(),
                        values: Localized::new(),
                        formatted: None,
                    },
                );
            }
        }
    }
    found
        .choices
        .retain(|name, _| occurrences.get(name) == Some(&1));
    found.simple.retain(|_, property| {
        property
            .path
            .last()
            .is_some_and(|item| occurrences.get(&item.name) == Some(&1))
    });
    if let Some(values) = root_title {
        // Root inventory fields use the unqualified key within this form path.
        found.simple.insert(
            ROOT_TITLE.into(),
            SimpleProperty {
                path: Vec::new(),
                values,
                formatted: None,
            },
        );
    }
    Some(found)
}

fn insert_captions(
    properties: &mut BTreeMap<String, SimpleProperty>,
    item: &XmlElement,
    scope: &NamespaceScope<'_>,
    path: &[ItemIdentity],
    include_tooltip: bool,
) {
    let Some(identity) = path.last() else {
        return;
    };
    for (tag, field) in [("title", "Title"), ("toolTip", "ToolTip")] {
        if tag == "toolTip" && !include_tooltip {
            continue;
        }
        let formatted = if tag == "title" {
            let Some(formatted) = text(item, "formatted") else {
                continue;
            };
            if formatted
                .as_deref()
                .is_some_and(|value| !matches!(value, "true" | "false"))
            {
                continue;
            }
            formatted
        } else {
            None
        };
        let values = localized_pairs(item, scope, tag).or_else(|| {
            (tag == "toolTip" && children(item).all(|child| child.name().local() != tag))
                .then(Localized::new)
        });
        if let Some(values) = values {
            properties.insert(
                format!("Item.{}.{field}", identity.name),
                SimpleProperty {
                    path: path.to_vec(),
                    values,
                    formatted,
                },
            );
        }
    }
}

fn tooltip_identity(item: &XmlElement) -> Option<ItemIdentity> {
    Some(ItemIdentity {
        model_class: "ExtendedTooltip",
        kind: text(item, "type")?,
        id: text(item, "id")??.parse().ok().filter(|id| *id > 0)?,
        name: text(item, "name")??,
    })
}

fn item_identity(item: &XmlElement, scope: &NamespaceScope<'_>) -> Option<ItemIdentity> {
    let model_class = [
        "FormField",
        "FormGroup",
        "Table",
        "Decoration",
        "Button",
        "Addition",
    ]
    .into_iter()
    .find(|class| scope.has_type(item, FORM_NS, class))?;
    if model_class == "Addition" {
        let extension = one_child(item, "extInfo")?;
        if !scope.matches(extension, None)
            || !scope.with_element(extension).has_type(
                extension,
                FORM_NS,
                "SearchStringAdditionExtInfo",
            )
        {
            return None;
        }
    }
    Some(ItemIdentity {
        model_class,
        kind: text(item, "type")?,
        id: text(item, "id")??.parse().ok().filter(|id| *id > 0)?,
        name: text(item, "name")??,
    })
}

fn menu_identity(container: &XmlElement, root: bool) -> Option<ItemIdentity> {
    if !container.attributes().is_empty() {
        return None;
    }
    let model_class = match container.name().raw() {
        "autoCommandBar" => "AutoCommandBar",
        "contextMenu" if !root => "ContextMenu",
        _ => return None,
    };
    let name = text(container, "name")??;
    let raw_id = text(container, "id")??;
    let id = if root && raw_id == "-1" {
        // The root auto command bar has the native implicit ID -1.
        0
    } else {
        raw_id.parse().ok().filter(|id| *id > 0)?
    };
    Some(ItemIdentity {
        model_class,
        kind: text(container, "type")?,
        id,
        name,
    })
}

fn simple_values(property: &EdtFormProperty<'_>, path: &[ItemIdentity]) -> Option<Localized> {
    let field = path.last()?;
    if field.model_class != "FormField" || !property.scope.matches(property.parent, None) {
        return None;
    }
    let extension_kind = match (property.tag, field.kind.as_deref()?) {
        ("format" | "inputHint" | "editFormat", "InputField") => "InputFieldExtInfo",
        ("format", "LabelField") => "LabelFieldExtInfo",
        ("editFormat", "CheckBoxField") => "CheckBoxFieldExtInfo",
        _ => return None,
    };
    if !property
        .scope
        .has_type(property.parent, FORM_NS, extension_kind)
    {
        return None;
    }
    localized_pairs(property.parent, &property.scope, property.tag)
}

fn localized_pairs(item: &XmlElement, scope: &NamespaceScope<'_>, tag: &str) -> Option<Localized> {
    let mut values = Localized::new();
    for pair in children(item).filter(|child| child.name().local() == tag) {
        insert_pair(&mut values, pair, scope)?;
    }
    (!values.is_empty()).then_some(values)
}

fn insert_pair(
    values: &mut Localized,
    pair: &XmlElement,
    scope: &NamespaceScope<'_>,
) -> Option<()> {
    if !scope.matches(pair, None)
        || values
            .insert(text(pair, "key")??, text(pair, "value")??)
            .is_some()
    {
        return None;
    }
    Some(())
}

fn choice_list(
    item: &XmlElement,
    scope: &NamespaceScope<'_>,
    keys: &BTreeMap<*const XmlElement, String>,
    path: Option<&[ItemIdentity]>,
) -> Option<ChoiceList> {
    let ext_info = one_child(item, "extInfo")?;
    let scope = scope.with_element(ext_info);
    let id = text(item, "id")??.parse().ok().filter(|id| *id > 0)?;
    let field_kind = text(item, "type")??;
    let radio_path = path
        .filter(|_| {
            field_kind == "RadioButtonField"
                && scope.matches(ext_info, None)
                && scope.has_type(ext_info, FORM_NS, "RadioButtonsFieldExtInfo")
        })
        .map(<[ItemIdentity]>::to_vec);
    let choices = children(ext_info)
        .filter(|child| child.name().local() == "choiceList")
        .map(|choice| read_choice(choice, &scope.with_element(choice), keys))
        .collect::<Option<Vec<_>>>()?;
    (!choices.is_empty()).then_some(ChoiceList {
        id,
        field_kind,
        radio_path,
        choices,
    })
}

fn read_choice(
    choice: &XmlElement,
    scope: &NamespaceScope<'_>,
    keys: &BTreeMap<*const XmlElement, String>,
) -> Option<Choice> {
    if !scope.matches(choice, None) {
        return None;
    }
    let value = one_child(choice, "value")?;
    let value_scope = scope.with_element(value);
    if !value_scope.matches(value, None) {
        return None;
    }
    let value_kind = [
        "ReferenceValue",
        "StringValue",
        "NumberValue",
        "UndefinedValue",
    ]
    .into_iter()
    .find(|kind| value_scope.has_type(value, CORE_NS, kind))?;
    if value_kind == "UndefinedValue"
        && (value.attributes().len() != 1 || !value.children().is_empty())
    {
        return None;
    }
    let inner = plain_choice_value_child(value, &value_scope);
    // The EDT ValueWriter uses the same typed empty xs:string for these two
    // encodings. Canonicalize only the comparison copy, keeping source XML as is.
    let explicit_empty_string =
        value_kind == "StringValue" && inner.is_some_and(|inner| inner.children().is_empty());
    let enum_reference = value_kind == "ReferenceValue"
        && inner.is_some_and(|inner| {
            matches!(inner.children(), [XmlNode::Text(text)] if enum_reference_literal(text.value()))
        })
        && choice.attributes().is_empty()
        && children(choice).all(|child| matches!(child.name().raw(), "presentation" | "value"));
    let mut captions = Localized::new();
    let mut typed = Vec::new();
    for node in choice.children() {
        if let XmlNode::Element(pair) = node
            && pair.name().local() == "presentation"
        {
            insert_pair(&mut captions, pair, scope)?;
        } else if explicit_empty_string
            && matches!(node, XmlNode::Element(element) if std::ptr::eq(element, value))
        {
            typed.push(XmlNode::Element(value.with_children(Vec::new())));
        } else {
            typed.push(node.clone());
        }
    }
    let key = keys.get(&std::ptr::from_ref(choice)).cloned();
    if key.is_some() == captions.is_empty() {
        return None;
    }
    Some(Choice {
        key,
        typed_payload: choice.with_children(typed),
        captions,
        enum_reference,
    })
}

fn plain_choice_value_child<'a>(
    value: &'a XmlElement,
    scope: &NamespaceScope<'_>,
) -> Option<&'a XmlElement> {
    let inner = one_child(value, "value")?;
    (value.attributes().len() == 1
        && inner.attributes().is_empty()
        && scope.matches(inner, None)
        && value.children().iter().all(|node| match node {
            XmlNode::Element(element) => std::ptr::eq(element, inner),
            XmlNode::Text(text) => text.value().trim().is_empty(),
            _ => false,
        }))
    .then_some(inner)
}

fn enum_reference_literal(reference: &str) -> bool {
    reference
        .strip_prefix("Enum.")
        .and_then(|reference| reference.split_once(".EnumValue."))
        .is_some_and(|(name, value)| {
            !name.is_empty()
                && !value.is_empty()
                && [name, value].into_iter().all(|part| {
                    part.chars()
                        .all(|character| character.is_alphanumeric() || character == '_')
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DictionaryProject, Domain, KeyCase, Storage, apply_xml_translations};
    use ibcmd_xml::source_tree::{SourceEntry, SourcePath};
    use std::path::Path;

    const MAIN: &str = "35bc58df-8aff-48dd-83a9-b60b0461f94d";
    const ACTIVE: &str = "8c7c0f24-f53d-4417-909e-bd2004760971";
    const PATH: &str = "src/Documents/TransferOrder/Forms/DocumentForm/Form.form";
    const SNAPSHOT: &str = "src/Documents/TransferOrder/Forms/DocumentForm/BaseForm/Form.form";
    const CONFIG: &str = "<Configuration><languages><name>English</name><languageCode>en</languageCode></languages><languages><name>Romanian</name><languageCode>ro</languageCode></languages><languages><name>Russian</name><languageCode>ru</languageCode></languages></Configuration>";

    fn entry(path: &str, text: &str) -> SourceEntry {
        SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec()).unwrap()
    }

    fn pair(language: &str, value: &str) -> String {
        format!("<presentation><key>{language}</key><value>{value}</value></presentation>")
    }

    fn form(first: &str, second: &str) -> String {
        format!(
            r#"<form:Form xmlns:form="{FORM_NS}" xmlns:core="{CORE_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
            <items xsi:type="form:FormField"><name>DeliveryMethod</name><id>362</id><type>InputField</type><extInfo xsi:type="form:InputFieldExtInfo">
                <choiceList>{first}<value xsi:type="core:ReferenceValue"><value>Enum.TransportMethods.EnumValue.SelfPickup</value></value></choiceList>
                <choiceList>{second}<value xsi:type="core:ReferenceValue"><value>Enum.TransportMethods.EnumValue.ToCustomer</value></value></choiceList>
            </extInfo></items></form:Form>"#
        )
    }

    fn tree(id: &str, active: &str, snapshot: Option<&str>) -> SourceTree {
        let adoption = snapshot.map_or_else(String::new, |_| {
            format!(r#" extendedConfigurationObject="{MAIN}""#)
        });
        let state = snapshot.map_or("", |_| {
            "<objectBelonging>Adopted</objectBelonging><extension><form>Extended</form></extension>"
        });
        let descriptor = format!(
            r#"<md:Document xmlns:md="{METADATA_NS}"><forms uuid="{id}"{adoption}><name>DocumentForm</name>{state}</forms></md:Document>"#
        );
        let mut entries = vec![
            entry("src/Configuration/Configuration.mdo", CONFIG),
            entry("src/Documents/TransferOrder/TransferOrder.mdo", &descriptor),
            entry(PATH, active),
        ];
        if let Some(snapshot) = snapshot {
            entries.push(entry(SNAPSHOT, snapshot));
        }
        SourceTree::new(entries).unwrap()
    }

    fn translate(active: &str, saved: &str, localized_main: &str, main_id: &str) -> SourceTree {
        translate_with(
            active,
            saved,
            localized_main,
            main_id,
            &["ro"],
            &BTreeMap::from([
                (
                    "src/Documents/TransferOrder/Forms/DocumentForm/Form_ro.lstr".into(),
                    concat!(
                        "Item.DeliveryMethod.ChoiceList.0.Presentation=Extension pickup\n",
                        "Item.DeliveryMethod.ChoiceList.1.Presentation=Extension delivery\n",
                        "Item.Amount.Format=NZ=Local\n",
                        "Item.Amount.InputHint=Extension hint\n",
                        "Item.Enabled.EditFormat=BF=Local; BT=Local\n",
                    )
                    .as_bytes()
                    .to_vec(),
                ),
                (
                    "src/Documents/TransferOrder/Forms/DocumentForm/BaseForm/Form_ro.lstr".into(),
                    b"Item.DeliveryMethod.ChoiceList.0.Presentation=Saved dictionary pickup\n"
                        .to_vec(),
                ),
            ]),
        )
    }

    fn translate_with(
        active: &str,
        saved: &str,
        main: &str,
        main_id: &str,
        languages: &[&str],
        sources: &BTreeMap<String, Vec<u8>>,
    ) -> SourceTree {
        let extensions =
            DictionaryProject::read_snapshot(Path::new("dictionary"), sources, "Ext").unwrap();
        let options = PreviewOptions {
            format: TranslationSourceFormat::Edt,
            owners: &["Ext", "Main"],
            domain: Domain::Interface,
            source_language: "en",
            target_languages: languages,
            storages: &[Storage::Context],
            key_case: KeyCase::Exact,
            placeholder_policy: Default::default(),
            scopes: &[],
            fill_empty_from_source: false,
        };
        apply_xml_translations(
            &tree(ACTIVE, active, Some(saved)),
            Some(&tree(main_id, main, None)),
            &[extensions],
            &options,
        )
        .unwrap()
        .tree
    }

    fn caption_form(title_extra: &str, tooltip_extra: &str, extended_extra: &str) -> String {
        format!(
            r#"<form:Form xmlns:form="{FORM_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
              <items xsi:type="form:FormGroup"><name>Details</name><id>10</id><type>UsualGroup</type>
                <items xsi:type="form:FormField"><name>Amount</name><id>11</id><type>InputField</type>
                  <title><key>en</key><value>Amount</value></title>{title_extra}
                  <toolTip><key>en</key><value>Enter amount</value></toolTip>{tooltip_extra}
                  <extendedTooltip><name>AmountHelp</name><id>12</id>
                    <title><key>en</key><value>Amount help</value></title>{extended_extra}
                  </extendedTooltip>
                </items>
              </items></form:Form>"#
        )
    }

    fn caption_dictionary(saved_russian_title: &str) -> BTreeMap<String, Vec<u8>> {
        let form = "src/Documents/TransferOrder/Forms/DocumentForm";
        let ro = b"Item.Amount.Title=Extension title\nItem.Amount.ToolTip=Extension tooltip\nItem.AmountHelp.Title=Extension extended help\n";
        let ru = |title: &str| {
            format!("Item.Amount.Title={title}\nItem.Amount.ToolTip=Russian extension hint\n")
                .into_bytes()
        };
        BTreeMap::from([
            (format!("{form}/Form_ro.lstr"), ro.to_vec()),
            (format!("{form}/BaseForm/Form_ro.lstr"), ro.to_vec()),
            (
                format!("{form}/Form_ru.lstr"),
                ru("Russian extension title"),
            ),
            (
                format!("{form}/BaseForm/Form_ru.lstr"),
                ru(saved_russian_title),
            ),
        ])
    }

    fn main_caption_form() -> String {
        caption_form(
            "<title><key>ro</key><value>Main title</value></title><title><key>ru</key><value>Russian main title</value></title>",
            "<toolTip><key>ro</key><value>Main tooltip</value></toolTip>",
            "<title><key>ro</key><value>Main extended help</value></title>",
        )
    }

    #[test]
    fn inherits_captions_only_when_the_complete_role_plans_agree() {
        let raw = caption_form("", "", "");
        let main = main_caption_form();
        for (saved_title, expected_ro, expected_ru) in [
            (
                "Russian extension title",
                "Main title",
                "Russian main title",
            ),
            (
                "Different saved title",
                "Extension title",
                "Russian extension title",
            ),
        ] {
            let translated = translate_with(
                &raw,
                &raw,
                &main,
                MAIN,
                &["ro", "ru"],
                &caption_dictionary(saved_title),
            );
            let active = read(&translated, PATH).unwrap();
            let props = form_properties(active.root()).unwrap();
            assert_eq!(props.simple["Item.Amount.Title"].values["ro"], expected_ro);
            assert_eq!(props.simple["Item.Amount.Title"].values["ru"], expected_ru);
            assert_eq!(
                props.simple["Item.Amount.ToolTip"].values["ro"],
                "Main tooltip"
            );
            assert_eq!(
                props.simple["Item.AmountHelp.Title"].values["ro"],
                "Main extended help"
            );
        }
    }

    #[test]
    fn edt_title_comparison_matches_copied_locale_values_in_the_saved_map() {
        let raw = caption_form("", "", "");
        let main = main_caption_form();
        let form_path = "src/Documents/TransferOrder/Forms/DocumentForm";
        let title = |value| format!("Item.Amount.Title={value}\n").into_bytes();
        for (active_ro, saved_ro, expected_ro) in [
            ("Amount", "Saved Romanian title", "Main title"),
            ("Russian title", "Saved Romanian title", "Main title"),
            (
                "New Romanian title",
                "Saved Romanian title",
                "New Romanian title",
            ),
            ("New Romanian title", "Amount", "New Romanian title"),
        ] {
            let sources = BTreeMap::from([
                (format!("{form_path}/Form_ro.lstr"), title(active_ro)),
                (
                    format!("{form_path}/BaseForm/Form_ro.lstr"),
                    title(saved_ro),
                ),
                (format!("{form_path}/Form_ru.lstr"), title("Russian title")),
                (
                    format!("{form_path}/BaseForm/Form_ru.lstr"),
                    title("Russian title"),
                ),
            ]);
            let translated = translate_with(&raw, &raw, &main, MAIN, &["ro", "ru"], &sources);
            let active = read(&translated, PATH).unwrap();
            let props = form_properties(active.root()).unwrap();
            assert_eq!(props.simple["Item.Amount.Title"].values["ro"], expected_ro);
        }
    }

    #[test]
    fn identical_dictionary_plans_do_not_hide_an_authored_caption() {
        let raw = caption_form("", "", "");
        let authored = caption_form(
            "<title><key>ro</key><value>Authored caption</value></title>",
            "",
            "",
        );
        let translated = translate_with(
            &authored,
            &raw,
            &main_caption_form(),
            MAIN,
            &["ro", "ru"],
            &caption_dictionary("Russian extension title"),
        );
        let active = read(&translated, PATH).unwrap();
        let props = form_properties(active.root()).unwrap();
        assert_eq!(
            props.simple["Item.Amount.Title"].values["ro"],
            "Extension title"
        );
        assert_eq!(
            props.simple["Item.Amount.ToolTip"].values["ro"],
            "Main tooltip"
        );
    }

    #[test]
    fn inherits_unchanged_edt_captions_after_reparenting_the_same_control() {
        let raw = caption_form("", "", "");
        let saved = raw.replace(
            "<name>Details</name><id>10</id>",
            "<name>OldDetails</name><id>14</id>",
        );
        let main = main_caption_form().replace(
            "<name>Details</name><id>10</id>",
            "<name>NewDetails</name><id>15</id>",
        );
        let sources = caption_dictionary("Russian extension title");
        let translate =
            |active, main| translate_with(active, &saved, main, MAIN, &["ro", "ru"], &sources);
        let translated = translate(&raw, &main);
        let active = read(&translated, PATH).unwrap();
        let properties = form_properties(active.root()).unwrap();
        for (key, caption) in [
            ("Item.Amount.Title", "Main title"),
            ("Item.Amount.ToolTip", "Main tooltip"),
            ("Item.AmountHelp.Title", "Main extended help"),
        ] {
            assert_eq!(properties.simple[key].values["ro"], caption);
        }

        let different_item = main.replace("<id>11</id>", "<id>21</id>");
        let authored = caption_form(
            "<title><key>ro</key><value>My caption</value></title>",
            "<toolTip><key>ro</key><value>My tooltip</value></toolTip>",
            "",
        );
        for (active, main) in [(&raw, &different_item), (&authored, &main)] {
            let translated = translate(active, main);
            let active = read(&translated, PATH).unwrap();
            let properties = form_properties(active.root()).unwrap();
            assert_eq!(
                properties.simple["Item.Amount.Title"].values["ro"],
                "Extension title"
            );
            assert_eq!(
                properties.simple["Item.Amount.ToolTip"].values["ro"],
                "Extension tooltip"
            );
        }
    }

    #[test]
    fn inherits_the_current_group_title_when_only_snapshot_group_id_is_stale() {
        let form = |parent_id, item_id, romanian| {
            format!(
                r#"<form:Form xmlns:form="{FORM_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
              <items xsi:type="form:FormGroup"><name>Details</name><id>{parent_id}</id><type>UsualGroup</type>
                <items xsi:type="form:FormGroup"><name>Amount</name><id>{item_id}</id><type>UsualGroup</type>
                  <title><key>en</key><value>Amount</value></title>{romanian}
                </items>
              </items></form:Form>"#,
            )
        };
        let active = form(10, 21, "");
        let main = form(
            12,
            21,
            "<title><key>ro</key><value>Main title</value></title>",
        );
        for (saved_parent, expected) in [(10, "Main title"), (11, "Extension title")] {
            let saved = form(saved_parent, 22, "");
            let result = translate_with(
                &active,
                &saved,
                &main,
                MAIN,
                &["ro", "ru"],
                &caption_dictionary("Russian extension title"),
            );
            let active = read(&result, PATH).unwrap();
            let properties = form_properties(active.root()).unwrap();
            assert_eq!(
                properties.simple["Item.Amount.Title"].values["ro"],
                expected
            );
        }
    }

    #[test]
    fn direct_tooltips_inherit_across_dictionary_differences_but_respect_raw_edits() {
        let raw = caption_form("", "", "");
        let authored = caption_form(
            "",
            "<toolTip><key>ro</key><value>Authored tooltip</value></toolTip>",
            "",
        );
        let main = main_caption_form();
        let sources = BTreeMap::from([
            (
                "src/Documents/TransferOrder/Forms/DocumentForm/Form_ro.lstr".into(),
                b"Item.Amount.ToolTip=Extension tooltip\nItem.Amount.Title=Extension title\nItem.AmountHelp.Title=Extension help title\n".to_vec(),
            ),
            (
                "src/Documents/TransferOrder/Forms/DocumentForm/BaseForm/Form_ro.lstr".into(),
                b"Item.Amount.ToolTip=Saved tooltip\nItem.Amount.Title=Saved title\nItem.AmountHelp.Title=Saved help title\n".to_vec(),
            ),
        ]);
        for (active, expected_tooltip) in [(&raw, "Main tooltip"), (&authored, "Extension tooltip")]
        {
            let translated = translate_with(active, &raw, &main, MAIN, &["ro"], &sources);
            let active = read(&translated, PATH).unwrap();
            let props = form_properties(active.root()).unwrap();
            assert_eq!(
                props.simple["Item.Amount.ToolTip"].values["ro"],
                expected_tooltip
            );
            assert_eq!(
                props.simple["Item.Amount.Title"].values["ro"],
                "Extension title"
            );
            assert_eq!(
                props.simple["Item.AmountHelp.Title"].values["ro"],
                "Extension help title"
            );
        }
    }

    #[test]
    fn inherits_current_source_only_tooltip_after_a_missing_or_stale_snapshot_slot() {
        let raw = caption_form("", "", "");
        let current = raw.replace("Enter amount</value>", "Enter amount.</value>");
        let present = "<toolTip><key>en</key><value>Enter amount</value></toolTip>";
        let missing = raw.replace(present, "");
        let main = main_caption_form().replace("Enter amount</value>", "Enter amount.</value>");
        let stale_source = raw.replace("Enter amount</value>", "Enter units</value>");
        let active_override = current.replace("Enter amount.</value>", "Enter a volume.</value>");
        let localized = caption_form(
            "",
            "<toolTip><key>ro</key><value>Authored tooltip</value></toolTip>",
            "",
        )
        .replace("Enter amount</value>", "Enter amount.</value>");
        let moved = missing.replace("<id>10</id>", "<id>50</id>");
        let empty_element = raw.replace(present, "<toolTip/>");
        for (active, saved, expected) in [
            (&current, &raw, "Main tooltip"),
            (&current, &missing, "Main tooltip"),
            (&current, &stale_source, "Main tooltip"),
            (&active_override, &missing, "Extension tooltip"),
            (&current, &moved, "Extension tooltip"),
            (&current, &empty_element, "Extension tooltip"),
            (&localized, &missing, "Extension tooltip"),
        ] {
            let translated = translate_with(
                active,
                saved,
                &main,
                MAIN,
                &["ro"],
                &caption_dictionary("Russian extension title"),
            );
            let active = read(&translated, PATH).unwrap();
            let properties = form_properties(active.root()).unwrap();
            assert_eq!(
                properties.simple["Item.Amount.ToolTip"].values["ro"],
                expected
            );
        }
    }

    #[test]
    fn root_title_requires_unchanged_raw_captions_and_matching_dictionary_plans() {
        let form = |extra: &str| {
            format!(
                r#"<form:Form xmlns:form="{FORM_NS}"><title><key>en</key><value>Order</value></title>{extra}</form:Form>"#,
            )
        };
        let raw = form("");
        let authored = form("<title><key>ro</key><value>Authored form title</value></title>");
        let main = form("<title><key>ro</key><value>Main form title</value></title>");
        for (active, saved_dictionary, expected) in [
            (&raw, "Extension form title", "Main form title"),
            (&raw, "Different saved title", "Extension form title"),
            (&authored, "Extension form title", "Extension form title"),
        ] {
            let sources = BTreeMap::from([
                (
                    "src/Documents/TransferOrder/Forms/DocumentForm/Form_ro.lstr".into(),
                    b"Title=Extension form title\n".to_vec(),
                ),
                (
                    "src/Documents/TransferOrder/Forms/DocumentForm/BaseForm/Form_ro.lstr".into(),
                    format!("Title={saved_dictionary}\n").into_bytes(),
                ),
            ]);
            let translated = translate_with(active, &raw, &main, MAIN, &["ro"], &sources);
            let active = read(&translated, PATH).unwrap();
            let saved = read(&translated, SNAPSHOT).unwrap();
            assert_eq!(
                form_properties(active.root()).unwrap().simple[ROOT_TITLE].values["ro"],
                expected
            );
            assert_eq!(
                form_properties(saved.root()).unwrap().simple[ROOT_TITLE].values["ro"],
                saved_dictionary
            );
        }
    }

    #[test]
    fn inherits_captions_inside_exact_edt_command_bars_and_context_menus() {
        let form = |caption: &str| {
            format!(
                r#"<form:Form xmlns:form="{FORM_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
                  <autoCommandBar><name>FormCommandBar</name><id>-1</id>
                    <items xsi:type="form:Button"><name>NewOrder</name><id>21</id>
                      <title><key>en</key><value>New</value></title>{caption}
                    </items>
                    <items xsi:type="form:Addition"><name>Search</name><id>23</id>
                      <title><key>en</key><value>Search</value></title>{caption}
                      <extInfo xsi:type="form:SearchStringAdditionExtInfo"/>
                    </items>
                  </autoCommandBar>
                  <items xsi:type="form:Table"><name>Lines</name><id>30</id>
                    <contextMenu><name>LinesMenu</name><id>31</id>
                      <items xsi:type="form:Button"><name>NewLine</name><id>33</id>
                        <title><key>en</key><value>New line</value></title>{caption}
                      </items>
                    </contextMenu>
                  </items>
                </form:Form>"#,
            )
        };
        let raw = form("");
        let main = form("<title><key>ro</key><value>Main caption</value></title>");
        let dictionary = concat!(
            "Item.NewOrder.Title=Extension caption\n",
            "Item.Search.Title=Extension caption\n",
            "Item.NewLine.Title=Extension caption\n",
        )
        .as_bytes()
        .to_vec();
        let sources = BTreeMap::from([
            (
                "src/Documents/TransferOrder/Forms/DocumentForm/Form_ro.lstr".into(),
                dictionary.clone(),
            ),
            (
                "src/Documents/TransferOrder/Forms/DocumentForm/BaseForm/Form_ro.lstr".into(),
                dictionary,
            ),
        ]);
        let changed_main = main.replace("<id>31</id>", "<id>32</id>").replace(
            "SearchStringAdditionExtInfo",
            "SearchControlAdditionExtInfo",
        );
        let changed_button = changed_main.replace("<id>33</id>", "<id>34</id>");
        let authored = form("<title><key>ro</key><value>Authored caption</value></title>");
        for (active, main, expected) in [
            (&raw, &main, ["Main caption"; 3]),
            (
                &raw,
                &changed_main,
                ["Main caption", "Main caption", "Extension caption"],
            ),
            (
                &raw,
                &changed_button,
                ["Main caption", "Extension caption", "Extension caption"],
            ),
            (&authored, &main, ["Extension caption"; 3]),
        ] {
            let translated = translate_with(active, &raw, main, MAIN, &["ro"], &sources);
            let active = read(&translated, PATH).unwrap();
            let properties = form_properties(active.root()).unwrap();
            for (key, caption) in [
                "Item.NewOrder.Title",
                "Item.NewLine.Title",
                "Item.Search.Title",
            ]
            .into_iter()
            .zip(expected)
            {
                assert_eq!(properties.simple[key].values["ro"], caption, "{key}");
            }
        }
    }

    #[test]
    fn reads_the_owning_translation_for_an_unchanged_typed_choice_list() {
        let first = pair("en", "Pickup from &lt;warehouse&gt;");
        let second = pair("en", "Delivery to customer");
        let raw = form(&first, &second);
        let localized_main = form(
            &format!("{first}{}", pair("ro", "Main pickup")),
            &format!("{second}{}", pair("ro", "Main delivery")),
        );
        let tree = translate(&raw, &raw, &localized_main, MAIN);
        let active = read(&tree, PATH).unwrap();
        let active = form_properties(active.root()).unwrap();
        let choices = &active.choices["DeliveryMethod"].choices;
        assert_eq!(choices[0].captions["ro"], "Main pickup");
        assert_eq!(choices[1].captions["ro"], "Main delivery");
        let saved = read(&tree, SNAPSHOT).unwrap();
        let saved = form_properties(saved.root()).unwrap();
        assert_eq!(
            saved.choices["DeliveryMethod"].choices[0].captions["ro"],
            "Saved dictionary pickup"
        );
    }

    fn typed_choice_form(kind: &str, extension_kind: &str, choices: &[(&str, &str)]) -> String {
        let choices = choices
            .iter()
            .map(|(caption, value)| format!("<choiceList>{caption}{value}</choiceList>"))
            .collect::<String>();
        format!(
            r#"<form:Form xmlns:form="{FORM_NS}" xmlns:core="{CORE_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
                <items xsi:type="form:FormField"><name>DeliveryMethod</name><id>362</id><type>{kind}</type>
                  <extInfo xsi:type="form:{extension_kind}">{choices}</extInfo></items></form:Form>"#,
        )
    }

    #[test]
    fn distinguishes_undefined_from_the_equivalent_spellings_of_empty_string_choices() {
        let build = |first_value: &str, localized: bool| {
            let first = pair("en", "All");
            let second = pair("en", "Ready");
            let (first, second) = if localized {
                (
                    first + &pair("ro", "Main pickup"),
                    second + &pair("ro", "Main delivery"),
                )
            } else {
                (first, second)
            };
            typed_choice_form(
                "InputField",
                "InputFieldExtInfo",
                &[
                    (&first, first_value),
                    (
                        &second,
                        r#"<value xsi:type="core:StringValue"><value>ready</value></value>"#,
                    ),
                ],
            )
        };
        let empty = r#"<value xsi:type="core:StringValue"/>"#;
        let explicit = r#"<value xsi:type="core:StringValue"><value/></value>"#;
        let undefined = r#"<value xsi:type="core:UndefinedValue"/>"#;
        let spaces = r#"<value xsi:type="core:StringValue"><value> </value></value>"#;
        let marked = r#"<value xsi:type="core:StringValue"><value xml:space="preserve"/></value>"#;
        for (active, saved, main, inherited) in [
            (empty, explicit, empty, true),
            (undefined, undefined, undefined, true),
            (undefined, empty, undefined, false),
            (empty, spaces, empty, false),
            (empty, marked, empty, false),
        ] {
            let tree = translate(
                &build(active, false),
                &build(saved, false),
                &build(main, true),
                MAIN,
            );
            let document = read(&tree, PATH).unwrap();
            let properties = form_properties(document.root()).unwrap();
            let choices = &properties.choices["DeliveryMethod"].choices;
            assert_eq!(
                choices[0].captions["ro"],
                if inherited {
                    "Main pickup"
                } else {
                    "Extension pickup"
                }
            );
            assert_eq!(
                choices[1].captions["ro"],
                if inherited {
                    "Main delivery"
                } else {
                    "Extension delivery"
                }
            );
            if saved == explicit {
                let saved = read(&tree, SNAPSHOT).unwrap();
                let field = one_child(saved.root(), "items").unwrap();
                let extension = one_child(field, "extInfo").unwrap();
                let first = children(extension).next().unwrap();
                let value = one_child(first, "value").unwrap();
                assert!(one_child(value, "value").is_some());
            }
        }
        let malformed = r#"<value xsi:type="core:UndefinedValue"><value/></value>"#;
        let document = XmlReader::from_slice(build(malformed, false).as_bytes()).unwrap();
        assert!(form_properties(document.root()).unwrap().choices.is_empty());
    }

    #[test]
    fn refreshes_a_stale_source_caption_only_for_the_same_single_enum_choice_and_matching_plans() {
        let build = |source: &str, extra: &str, reference: &str| {
            let value = format!(
                r#"<value xsi:type="core:ReferenceValue"><value>{reference}</value></value>"#
            );
            typed_choice_form(
                "RadioButtonField",
                "RadioButtonsFieldExtInfo",
                &[(&(pair("en", source) + extra), &value)],
            )
        };
        let reference = "Enum.PackageTypes.EnumValue.CargoItem";
        let raw = build("Part of parent unit", "", reference);
        let saved = build("Part of owner unit", "", reference);
        let main = build(
            "Part of parent unit",
            &(pair("ro", "Main pickup") + &pair("ru", "Main RU")),
            reference,
        );
        let authored = build(
            "Part of parent unit",
            &pair("ro", "Authored caption"),
            reference,
        );
        let changed = build(
            "Part of owner unit",
            "",
            "Enum.PackageTypes.EnumValue.Pallet",
        );
        let moved = saved.replace("<id>362</id>", "<id>363</id>");
        let sources = |saved_ru| {
            let directory = "src/Documents/TransferOrder/Forms/DocumentForm";
            let dictionary = |caption| {
                format!("Item.DeliveryMethod.ChoiceList.0.Presentation={caption}\n").into_bytes()
            };
            BTreeMap::from([
                (
                    format!("{directory}/Form_ro.lstr"),
                    dictionary("Extension pickup"),
                ),
                (
                    format!("{directory}/BaseForm/Form_ro.lstr"),
                    dictionary("Extension pickup"),
                ),
                (
                    format!("{directory}/Form_ru.lstr"),
                    dictionary("Extension RU"),
                ),
                (
                    format!("{directory}/BaseForm/Form_ru.lstr"),
                    dictionary(saved_ru),
                ),
            ])
        };
        for (active, saved, saved_ru, expected) in [
            (&raw, &saved, "Extension RU", "Main pickup"),
            (&raw, &saved, "Different saved RU", "Extension pickup"),
            (&authored, &saved, "Extension RU", "Extension pickup"),
            (&raw, &changed, "Extension RU", "Extension pickup"),
            (&raw, &moved, "Extension RU", "Extension pickup"),
        ] {
            let result = translate_with(
                active,
                saved,
                &main,
                MAIN,
                &["ro", "ru"],
                &sources(saved_ru),
            );
            let active = read(&result, PATH).unwrap();
            let properties = form_properties(active.root()).unwrap();
            assert_eq!(
                properties.choices["DeliveryMethod"].choices[0].captions["ro"],
                expected
            );
        }
    }

    #[test]
    fn preserves_extension_authority_for_changes_to_any_choice_or_its_binding() {
        let first = pair("en", "Pickup");
        let second = pair("en", "Delivery");
        let raw = form(&first, &second);
        let localized_main = form(
            &format!("{first}{}", pair("ro", "Main pickup")),
            &format!("{second}{}", pair("ro", "Main delivery")),
        );
        let changed_locale = form(&first, &format!("{second}{}", pair("ro", "Authored")));
        let changed_value = raw.replace("EnumValue.ToCustomer", "EnumValue.ByCarrier");
        let changed_order = raw
            .replace("EnumValue.SelfPickup", "Temporary")
            .replace("EnumValue.ToCustomer", "EnumValue.SelfPickup")
            .replace("Temporary", "EnumValue.ToCustomer");
        let stale_saved = raw
            .replace("Delivery", "Dispatch")
            .replace("DispatchMethod", "DeliveryMethod");
        let unrelated_main =
            localized_main.replace("<value>Delivery</value>", "<value>Dispatch</value>");
        for (active, saved, main, id) in [
            (&changed_locale, &raw, &localized_main, MAIN),
            (&changed_value, &raw, &localized_main, MAIN),
            (&changed_order, &raw, &localized_main, MAIN),
            (&raw, &stale_saved, &localized_main, MAIN),
            (&raw, &raw, &unrelated_main, MAIN),
            (
                &raw,
                &raw,
                &localized_main,
                "35bc58df-8aff-48dd-83a9-b60b0461f94e",
            ),
        ] {
            let tree = translate(active, saved, main, id);
            let active = read(&tree, PATH).unwrap();
            let active = form_properties(active.root()).unwrap();
            let choices = &active.choices["DeliveryMethod"].choices;
            assert_eq!(choices[0].captions["ro"], "Extension pickup");
            assert_eq!(choices[1].captions["ro"], "Extension delivery");
        }
    }

    fn simple_form(romanian: Option<(&str, &str, &str)>) -> String {
        let values = |tag: &str, english: &str, romanian: Option<&str>| {
            let translated = romanian.map_or_else(String::new, |text| {
                format!("<{tag}><key>ro</key><value>{text}</value></{tag}>")
            });
            format!("<{tag}><key>en</key><value>{english}</value></{tag}>{translated}")
        };
        let format = values("format", "NZ=Zero", romanian.map(|values| values.0));
        let hint = values("inputHint", "Enter amount", romanian.map(|values| values.1));
        let edit = values(
            "editFormat",
            "BF=No; BT=Yes",
            romanian.map(|values| values.2),
        );
        format!(
            r#"<form:Form xmlns:form="{FORM_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
                <items xsi:type="form:FormGroup"><name>Details</name><id>10</id><type>UsualGroup</type>
                    <items xsi:type="form:FormField"><name>Amount</name><id>11</id><type>InputField</type>
                        <extInfo xsi:type="form:InputFieldExtInfo">{format}{hint}</extInfo></items>
                    <items xsi:type="form:FormField"><name>Enabled</name><id>12</id><type>CheckBoxField</type>
                        <extInfo xsi:type="form:CheckBoxFieldExtInfo">{edit}</extInfo></items>
                </items></form:Form>"#
        )
    }

    #[test]
    fn inherits_simple_properties_only_from_the_matching_typed_field_and_ancestor() {
        const CHECKS: [(&str, &str, &str); 3] = [
            ("Item.Amount.Format", "NZ=Principal", "NZ=Local"),
            ("Item.Amount.InputHint", "Main hint", "Extension hint"),
            (
                "Item.Enabled.EditFormat",
                "BF=Nu; BT=Da",
                "BF=Local; BT=Local",
            ),
        ];
        let raw = simple_form(None);
        let main = simple_form(Some(("NZ=Principal", "Main hint", "BF=Nu; BT=Da")));
        let inherited = translate(&raw, &raw, &main, MAIN);
        let doc = read(&inherited, PATH).unwrap();
        let props = form_properties(doc.root()).unwrap();
        for (key, main, _) in CHECKS {
            assert_eq!(props.simple[key].values["ro"], main);
        }

        let moved_main = main.replace("<id>10</id>", "<id>20</id>");
        let different = translate(&raw, &raw, &moved_main, MAIN);
        let doc = read(&different, PATH).unwrap();
        let props = form_properties(doc.root()).unwrap();
        for (key, _, extension) in CHECKS {
            assert_eq!(props.simple[key].values["ro"], extension);
        }
    }

    #[test]
    fn inherits_typed_current_values_from_an_empty_label_format_and_stale_input_hint() {
        let captions = |name: &str, en: &str, translated: Option<(&str, &str)>| {
            let mut result = format!("<{name}><key>en</key><value>{en}</value></{name}>");
            if let Some((language, value)) = translated {
                result.push_str(&format!(
                    "<{name}><key>{language}</key><value>{value}</value></{name}>"
                ));
            }
            result
        };
        let form = |format: &str, input_hint: &str| {
            format!(
                r#"<form:Form xmlns:form="{FORM_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
              <items xsi:type="form:FormField"><name>Amount</name><id>11</id><type>LabelField</type>
                <extInfo xsi:type="form:LabelFieldExtInfo">{format}</extInfo></items>
              <items xsi:type="form:FormField"><name>Employee</name><id>12</id><type>InputField</type>
                <extInfo xsi:type="form:InputFieldExtInfo">{input_hint}</extInfo></items>
            </form:Form>"#,
            )
        };
        let current_format = "NFD=2; NZ=0.00; NLZ=";
        let base_format = "NFD=2; NZ=0,00; NLZ=";
        let active = form(
            &captions("format", current_format, None),
            &captions("inputHint", "Job title", None),
        );
        let saved = form("", &captions("inputHint", "Position", None));
        let main = form(
            &captions("format", current_format, Some(("ru", base_format))),
            &captions("inputHint", "Job title", Some(("ro", "Funcție"))),
        );
        let authored = form(
            &captions("format", current_format, Some(("ru", "NZ=Override"))),
            &captions("inputHint", "Job title", Some(("ro", "Authored hint"))),
        );
        let changed_snapshot = form(
            &captions("format", "NZ=Old format", None),
            &captions("inputHint", "Position", Some(("ro", "Authored hint"))),
        );
        let different_fields = saved
            .replace("<id>11</id>", "<id>15</id>")
            .replace("<id>12</id>", "<id>16</id>");
        let sources = BTreeMap::from([
            (
                "src/Documents/TransferOrder/Forms/DocumentForm/Form_ru.lstr".into(),
                format!("Item.Amount.Format={current_format}\n").into_bytes(),
            ),
            (
                "src/Documents/TransferOrder/Forms/DocumentForm/Form_ro.lstr".into(),
                b"Item.Employee.InputHint=Position\n".to_vec(),
            ),
        ]);
        for (active, saved, expected_format, expected_hint) in [
            (&active, &saved, base_format, "Funcție"),
            (&authored, &saved, current_format, "Position"),
            (&active, &changed_snapshot, current_format, "Position"),
            (&active, &different_fields, current_format, "Position"),
        ] {
            let result = translate_with(active, saved, &main, MAIN, &["ro", "ru"], &sources);
            let active = read(&result, PATH).unwrap();
            let properties = form_properties(active.root()).unwrap();
            assert_eq!(
                properties.simple["Item.Amount.Format"].values["ru"],
                expected_format
            );
            assert_eq!(
                properties.simple["Item.Employee.InputHint"].values["ro"],
                expected_hint
            );
        }
    }

    #[test]
    fn inherits_edit_format_in_both_layouts_through_groups_added_to_main() {
        fn group(name: &str, id: u32, kind: &str, contents: &str) -> String {
            format!(
                r#"<items xsi:type="form:FormGroup"><name>{name}</name><id>{id}</id><type>{kind}</type>{contents}</items>"#
            )
        }

        let layout = |wrapped: &str| {
            format!(
                r#"<form:Form xmlns:form="{FORM_NS}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">{}</form:Form>"#,
                group("Details", 10, "UsualGroup", wrapped)
            )
        };
        let field = |localized| {
            let romanian = if localized {
                "<editFormat><key>ro</key><value>BF=Nu; BT=Da</value></editFormat>"
            } else {
                ""
            };
            group(
                "Inner",
                11,
                "UsualGroup",
                &format!(
                    r#"<items xsi:type="form:FormField"><name>Enabled</name><id>12</id><type>InputField</type><extInfo xsi:type="form:InputFieldExtInfo">
                    <editFormat><key>en</key><value>BF=No; BT=Yes</value></editFormat>{romanian}
                    </extInfo></items>"#
                ),
            )
        };
        let raw = layout(&field(false));
        let added = group("Wrapper2", 22, "UsualGroup", &field(true));
        let main = layout(&group("Wrapper1", 21, "UsualGroup", &added));
        let dictionary = BTreeMap::from([
            (
                PATH.replace("Form.form", "Form_ro.lstr"),
                b"Item.Enabled.EditFormat=BF=Active; BT=Active\n".to_vec(),
            ),
            (
                SNAPSHOT.replace("Form.form", "Form_ro.lstr"),
                b"Item.Enabled.EditFormat=BF=Saved; BT=Saved\n".to_vec(),
            ),
        ]);
        let unchanged = translate_with(&raw, &raw, &main, MAIN, &["ro"], &dictionary);
        for path in [PATH, SNAPSHOT] {
            let doc = read(&unchanged, path).unwrap();
            let properties = form_properties(doc.root()).unwrap();
            assert_eq!(
                properties.simple["Item.Enabled.EditFormat"].values["ro"],
                "BF=Nu; BT=Da"
            );
        }

        let wrong_id = main.replace("<id>12</id>", "<id>13</id>");
        let duplicate_id = main.replace("<id>22</id>", "<id>11</id>");
        let wrong_type = layout(&group("Wrapper1", 21, "Pages", &added));
        let different_ancestor = main.replace("<id>10</id>", "<id>40</id>");
        let edited = raw.replace("BF=No; BT=Yes", "BF=Changed; BT=Changed");
        for (active, main) in [
            (&raw, &wrong_id),
            (&raw, &duplicate_id),
            (&raw, &wrong_type),
            (&raw, &different_ancestor),
            (&edited, &main),
        ] {
            let tree = translate_with(active, &raw, main, MAIN, &["ro"], &dictionary);
            for (path, expected) in [
                (PATH, "BF=Active; BT=Active"),
                (SNAPSHOT, "BF=Saved; BT=Saved"),
            ] {
                let doc = read(&tree, path).unwrap();
                let properties = form_properties(doc.root()).unwrap();
                assert_eq!(
                    properties.simple["Item.Enabled.EditFormat"].values["ro"],
                    expected
                );
            }
        }
    }

    #[test]
    fn keeps_authored_simple_property_overrides_and_rejects_a_malformed_field_kind() {
        let raw = simple_form(None);
        let main = simple_form(Some(("NZ=Principal", "Main hint", "BF=Nu; BT=Da")));
        let custom = simple_form(Some(("NZ=Custom", "Custom hint", "BF=Custom; BT=Custom")));
        let overridden = translate(&custom, &raw, &main, MAIN);
        let doc = read(&overridden, PATH).unwrap();
        let props = form_properties(doc.root()).unwrap();
        for (key, extension) in [
            ("Item.Amount.Format", "NZ=Local"),
            ("Item.Amount.InputHint", "Extension hint"),
            ("Item.Enabled.EditFormat", "BF=Local; BT=Local"),
        ] {
            assert_eq!(props.simple[key].values["ro"], extension);
        }

        // The normal EDT inventory accepts label Format keys, but this
        // InputField cannot inherit its Format from LabelFieldExtInfo.
        let malformed = |form: &str| form.replace("InputFieldExtInfo", "LabelFieldExtInfo");
        let rejected = translate(&malformed(&raw), &malformed(&raw), &malformed(&main), MAIN);
        let doc = read(&rejected, PATH).unwrap();
        let root = doc.root();
        let format = edt_form_nested_properties(root)
            .unwrap()
            .into_iter()
            .find(|item| item.key == "Item.Amount.Format")
            .unwrap();
        assert!(children(format.parent).any(|field| {
            field.name().raw() == "format"
                && text(field, "value").flatten().as_deref() == Some("NZ=Local")
        }));
        let props = form_properties(root).unwrap();
        assert!(!props.simple.contains_key("Item.Amount.Format"));
        assert_eq!(
            props.simple["Item.Enabled.EditFormat"].values["ro"],
            "BF=Nu; BT=Da"
        );
    }
}
