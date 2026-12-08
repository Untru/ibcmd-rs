//! Projects a verified main-form title onto a stale detached BaseForm control.

use std::collections::{BTreeMap, BTreeSet};

use super::adopted_form_commands::{controls, form, matching_control, rewrite, snapshot};
use super::adopted_form_data_paths::field;
use super::{attr, elements, scalar};
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const LOCALIZED_NS: &str = "http://v8.1c.ru/8.1/data/core";

/// The caller has resolved the main form by the exact adopted metadata UUID.
/// Its translated title can refresh a stale or untranslated snapshot or
/// supply a missing title when the active control agrees with the main form.
pub fn project_inherited_base_form_titles(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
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
    let mut titles = BTreeMap::new();
    for saved in &base_controls {
        if !matches!(saved.node.name().raw(), "Button" | "InputField")
            || matching_control(&base_controls, saved).is_none()
        {
            continue;
        }
        let Some(live) = matching_control(&own_controls, saved) else {
            continue;
        };
        let Some(parent) = matching_control(&main_controls, saved) else {
            continue;
        };
        if let Some(title) = inherited_title(saved.node, live.node, parent.node) {
            titles.insert(saved.node as *const XmlElement, (title, live.node));
        }
    }
    if titles.is_empty() {
        return None;
    }
    let root = rewrite(own, &|node, children| {
        if let Some((title, live)) = titles.get(&(node as *const XmlElement)) {
            write_title(children, title, live);
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

fn inherited_title<'a>(
    saved: &XmlElement,
    live: &XmlElement,
    main: &'a XmlElement,
) -> Option<&'a XmlElement> {
    let main_title = field(main, "Title")??;
    let main_variants = localized_variants(main_title)?;
    let live_variants = localized_variants(field(live, "Title")??)?;
    let &(locale, current_title) = main_variants.first()?;
    if current_title.trim().is_empty() || live_variants.first() != main_variants.first() {
        return None;
    }
    match field(saved, "Title")? {
        Some(saved_title) => {
            let saved_variants = localized_variants(saved_title)?;
            let &(saved_locale, saved_value) = saved_variants.first()?;
            let stale = saved_value != current_title;
            let fallback = saved_variants.iter().all(|(_, text)| *text == saved_value);
            // A translation of an older title is stale together with that
            // title. A current title can have its own explicit translations.
            if saved_value.trim().is_empty()
                || saved_locale != locale
                || !(stale || fallback)
                || (saved_variants.len() == main_variants.len()
                    && saved_variants
                        .iter()
                        .all(|value| main_variants.contains(value)))
            {
                return None;
            }
            Some(main_title)
        }
        None => Some(main_title),
    }
}

fn localized_variants(title: &XmlElement) -> Option<Vec<(&str, &str)>> {
    if !is_plain_container(title) {
        return None;
    }
    let mut languages = BTreeSet::new();
    elements(title)
        .map(|item| {
            if item.name().raw() != "v8:item"
                || !is_plain_container(item)
                || elements(item).count() != 2
            {
                return None;
            }
            let lang =
                scalar(item, "v8:lang").filter(|lang| !lang.is_empty() && lang.trim() == *lang)?;
            let text = scalar(item, "v8:content")?;
            languages.insert(lang).then_some((lang, text))
        })
        .collect()
}

fn is_plain_container(node: &XmlElement) -> bool {
    node.attributes().is_empty()
        && node.children().iter().all(|child| {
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

fn write_title(children: &mut Vec<XmlNode>, title: &XmlElement, live: &XmlElement) {
    let has_tag = |node: &XmlNode, name: &str| matches!(node, XmlNode::Element(element) if element.name().raw() == name);
    if let Some(existing) = children.iter_mut().find(|node| has_tag(node, "Title")) {
        *existing = XmlNode::Element(title.clone());
        return;
    }
    // The active counterpart supplies the position, not the localized text.
    let offset = elements(live)
        .skip_while(|element| element.name().raw() != "Title")
        .skip(1)
        .find_map(|following| {
            children
                .iter()
                .position(|node| has_tag(node, following.name().raw()))
        })
        .unwrap_or(children.len());
    children.insert(offset, XmlNode::Element(title.clone()));
}

#[cfg(test)]
mod tests {
    use super::project_inherited_base_form_titles as project;
    use crate::equal_ignoring_source_formatting;

    fn title(values: &[(&str, &str)]) -> String {
        let mut title = "<Title>".to_owned();
        for (lang, text) in values {
            title.push_str(&format!(
                "<v8:item><v8:lang>{lang}</v8:lang><v8:content>{text}</v8:content></v8:item>"
            ));
        }
        title.push_str("</Title>");
        title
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
            title(&[("de", "Rechnung"), ("ro", "Document")]),
            title(&[("de", "Dokument"), ("de", "Dokument")]),
            title(&[("ro", "Dokument")]),
        ] {
            let own = form(&active, Some(&layout("InputField", &snapshot_title)));
            assert!(project(own.as_bytes(), main.as_bytes()).is_none());
        }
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
