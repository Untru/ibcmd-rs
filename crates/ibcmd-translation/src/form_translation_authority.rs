//! Chooses translations of adopted EDT choice lists before dictionary edits.

use crate::inventory::{NamespaceScope, children, edt_form_nested_properties, leaf_text};
use crate::{Inventory, PreviewOptions, PreviewStatus};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_edt::TranslationSourceFormat;
use ibcmd_xml::source_elements_equal;
use ibcmd_xml::source_tree::SourceTree;
use ibcmd_xml::{AttributeKind, XmlDocument, XmlElement, XmlNode, XmlReader};
use std::collections::BTreeMap;

const FORM_NS: &str = "http://g5.1c.ru/v8/dt/form";
const METADATA_NS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass";
const CORE_NS: &str = "http://g5.1c.ru/v8/dt/mcore";

type Localized = BTreeMap<String, String>;
type Authority = BTreeMap<String, Localized>;

pub(super) fn apply(
    active: &SourceTree,
    main: &SourceTree,
    options: &PreviewOptions<'_>,
    inventory: &mut Inventory,
) {
    if options.format != TranslationSourceFormat::Edt {
        return;
    }
    let source_language = options.source_language.to_ascii_lowercase();
    let mut plans = BTreeMap::<String, Option<Authority>>::new();
    for entry in &mut inventory.entries {
        let (Some(key), Some(language)) = (&entry.location.key, &entry.target_language) else {
            continue;
        };
        if !key.contains(".ChoiceList.")
            || !matches!(
                entry.status,
                PreviewStatus::Translated
                    | PreviewStatus::Cleared
                    | PreviewStatus::Unchanged
                    | PreviewStatus::Missing
                    | PreviewStatus::Empty
            )
        {
            continue;
        }
        let path = &entry.location.source_path;
        let plan = plans
            .entry(path.clone())
            .or_insert_with(|| form_authority(active, main, path, &source_language));
        let Some(value) = plan
            .as_ref()
            .and_then(|plan| plan.get(key))
            .and_then(|variants| variants.get(language))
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
    }
}

fn form_authority(
    extension: &SourceTree,
    main: &SourceTree,
    active_path: &str,
    source_language: &str,
) -> Option<Authority> {
    let directory = active_path.strip_suffix("/Form.form")?;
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

    let active = read(extension, active_path)?;
    let saved = read(extension, &format!("{directory}/BaseForm/Form.form"))?;
    let translated_main = read(main, active_path)?;
    choices_authority(
        active.root(),
        saved.root(),
        translated_main.root(),
        source_language,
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
    let mut values = element.attributes().iter().filter_map(|attribute| {
        matches!(attribute.kind(), AttributeKind::Ordinary(key) if key.raw() == name)
            .then(|| attribute.value())
    });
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
}

struct ChoiceList {
    id: u32,
    field_kind: String,
    choices: Vec<Choice>,
}

fn choices_authority(
    active: &XmlElement,
    saved: &XmlElement,
    main: &XmlElement,
    source_language: &str,
) -> Option<Authority> {
    let active = choice_lists(active)?;
    let saved = choice_lists(saved)?;
    let main = choice_lists(main)?;
    let mut authority = Authority::new();
    for (name, active) in active {
        let (Some(saved), Some(main)) = (saved.get(&name), main.get(&name)) else {
            continue;
        };
        let choices = active.choices.iter().zip(&saved.choices).zip(&main.choices);
        if active.id != saved.id
            || active.id != main.id
            || active.field_kind != saved.field_kind
            || active.field_kind != main.field_kind
            || active.choices.len() != saved.choices.len()
            || active.choices.len() != main.choices.len()
            || !choices.clone().all(|((active, saved), main)| {
                source_elements_equal(&active.typed_payload, &saved.typed_payload)
                    && source_elements_equal(&active.typed_payload, &main.typed_payload)
                    && active.captions == saved.captions
                    && same_source(&active.captions, &main.captions, source_language)
            })
        {
            continue;
        }
        for ((active, _), main) in choices {
            if let Some(key) = &active.key {
                authority.insert(key.clone(), main.captions.clone());
            }
        }
    }
    Some(authority)
}

fn same_source(active: &Localized, main: &Localized, source_language: &str) -> bool {
    (active.is_empty() && main.is_empty())
        || active.get(source_language).is_some_and(|source| {
            !source.trim().is_empty() && main.get(source_language) == Some(source)
        })
}

fn choice_lists(root: &XmlElement) -> Option<BTreeMap<String, ChoiceList>> {
    let scope = NamespaceScope::default().with_element(root);
    if root.name().local() != "Form" || !scope.matches(root, Some(FORM_NS)) {
        return None;
    }
    let keys = edt_form_nested_properties(root)
        .ok()?
        .into_iter()
        .filter(|property| property.tag == "presentation" && property.key.contains(".ChoiceList."))
        .map(|property| (std::ptr::from_ref(property.parent), property.key))
        .collect::<BTreeMap<_, _>>();
    let mut items = vec![(root, scope)];
    let mut occurrences = BTreeMap::<String, usize>::new();
    let mut lists = BTreeMap::new();
    while let Some((item, scope)) = items.pop() {
        items.extend(children(item).filter_map(|child| {
            (child.name().raw() == "items" && scope.matches(child, None))
                .then(|| (child, scope.with_element(child)))
        }));
        let Some(Some(name)) = text(item, "name") else {
            continue;
        };
        *occurrences.entry(name.clone()).or_default() += 1;
        if scope.has_type(item, FORM_NS, "FormField")
            && let Some(list) = choice_list(item, &scope, &keys)
        {
            lists.insert(name, list);
        }
    }
    lists.retain(|name, _| occurrences.get(name) == Some(&1));
    Some(lists)
}

fn choice_list(
    item: &XmlElement,
    scope: &NamespaceScope<'_>,
    keys: &BTreeMap<*const XmlElement, String>,
) -> Option<ChoiceList> {
    let ext_info = one_child(item, "extInfo")?;
    let scope = scope.with_element(ext_info);
    let id = text(item, "id")??.parse().ok().filter(|id| *id > 0)?;
    let field_kind = text(item, "type")??;
    let choices = children(ext_info)
        .filter(|child| child.name().local() == "choiceList")
        .map(|choice| read_choice(choice, &scope.with_element(choice), keys))
        .collect::<Option<Vec<_>>>()?;
    (!choices.is_empty()).then_some(ChoiceList {
        id,
        field_kind,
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
    if !value_scope.matches(value, None)
        || !["ReferenceValue", "StringValue", "NumberValue"]
            .iter()
            .any(|kind| value_scope.has_type(value, CORE_NS, kind))
    {
        return None;
    }
    let mut captions = Localized::new();
    let mut typed = Vec::new();
    for node in choice.children() {
        if let XmlNode::Element(pair) = node
            && pair.name().local() == "presentation"
        {
            if !scope.matches(pair, None)
                || captions
                    .insert(text(pair, "key")??, text(pair, "value")??)
                    .is_some()
            {
                return None;
            }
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
    const CONFIG: &str = "<Configuration><languages><name>English</name><languageCode>en</languageCode></languages><languages><name>Romanian</name><languageCode>ro</languageCode></languages></Configuration>";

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
        let extensions = DictionaryProject::read_snapshot(
            Path::new("dictionary"),
            &BTreeMap::from([
                (
                    "src/Documents/TransferOrder/Forms/DocumentForm/Form_ro.lstr".into(),
                    b"Item.DeliveryMethod.ChoiceList.0.Presentation=Extension pickup\nItem.DeliveryMethod.ChoiceList.1.Presentation=Extension delivery\n".to_vec(),
                ),
                (
                    "src/Documents/TransferOrder/Forms/DocumentForm/BaseForm/Form_ro.lstr".into(),
                    b"Item.DeliveryMethod.ChoiceList.0.Presentation=Saved dictionary pickup\n".to_vec(),
                ),
            ]),
            "Ext",
        )
        .unwrap();
        let options = PreviewOptions {
            format: TranslationSourceFormat::Edt,
            owners: &["Ext", "Main"],
            domain: Domain::Interface,
            source_language: "en",
            target_languages: &["ro"],
            storages: &[Storage::Context],
            key_case: KeyCase::Exact,
            placeholder_policy: Default::default(),
            scopes: &[],
        };
        apply_xml_translations(
            &tree(ACTIVE, active, Some(saved)),
            Some(&tree(main_id, localized_main, None)),
            &[extensions],
            &options,
        )
        .unwrap()
        .tree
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
        let active = choice_lists(active.root()).unwrap();
        let choices = &active["DeliveryMethod"].choices;
        assert_eq!(choices[0].captions["ro"], "Main pickup");
        assert_eq!(choices[1].captions["ro"], "Main delivery");
        let saved = read(&tree, SNAPSHOT).unwrap();
        let saved = choice_lists(saved.root()).unwrap();
        assert_eq!(
            saved["DeliveryMethod"].choices[0].captions["ro"],
            "Saved dictionary pickup"
        );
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
            let active = choice_lists(active.root()).unwrap();
            let choices = &active["DeliveryMethod"].choices;
            assert_eq!(choices[0].captions["ro"], "Extension pickup");
            assert_eq!(choices[1].captions["ro"], "Extension delivery");
        }
    }
}
