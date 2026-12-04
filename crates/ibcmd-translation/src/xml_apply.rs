use crate::inventory::{
    DESIGNER_DATA_CORE, canonical_field, child, children, field_key, form_member, leaf_text,
    metadata_properties, nested_edt_metadata_prefix, preview_selected,
};
use crate::template::{self, MXL_NAMESPACE};
use crate::{DictionaryProject, Domain, Inventory, PreviewOptions, PreviewStatus};
use ibcmd_core::{identity::ObjectUuid, source_policy::SourceOperationPolicy};
use ibcmd_edt::{TranslationResourceKind, TranslationSourceFormat, translation_resource};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use ibcmd_xml::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlText, XmlWriter};
use std::collections::{BTreeMap, BTreeSet};

pub struct XmlTranslation {
    pub tree: SourceTree,
    pub changed: Vec<SourcePath>,
    pub inventory: Inventory,
}

type FieldEdits<'a> = BTreeMap<&'a str, Vec<(&'a str, &'a str)>>;

/// Plans and validates supported XML property edits before returning a complete
/// translated tree. An extension can supply its owning base configuration in
/// the same source format to resolve inherited languages.
pub fn apply_xml_translations(
    tree: &SourceTree,
    base: Option<&SourceTree>,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
) -> Result<XmlTranslation, String> {
    if options.domain != Domain::Interface {
        return Err("XML interface translation requires the interface domain".into());
    }
    let inventory = preview_selected(tree, projects, options, None, |kind| {
        kind != TranslationResourceKind::Module
    })?;
    let languages = interface_languages(tree, base, options)?;

    let mut plans: BTreeMap<&str, FieldEdits<'_>> = BTreeMap::new();
    for edit in &inventory.entries {
        match edit.status {
            PreviewStatus::Translated => {
                let (Some(key), Some(lang), Some(value)) = (
                    edit.location.key.as_deref(),
                    edit.target_language.as_deref(),
                    edit.value.as_deref(),
                ) else {
                    return Err("incomplete translation plan".into());
                };
                plans
                    .entry(&edit.location.source_path)
                    .or_default()
                    .entry(key)
                    .or_default()
                    .push((lang, value));
            }
            PreviewStatus::Conflict | PreviewStatus::ReadError => {
                return Err(format!(
                    "cannot translate {} ({:?}, {:?}): {}",
                    edit.location.source_path,
                    edit.status,
                    edit.location.key,
                    edit.detail
                        .as_deref()
                        .unwrap_or("dictionary entries disagree")
                ));
            }
            _ => (),
        }
    }

    let mut entries = Vec::with_capacity(tree.entries().len());
    let mut changed = Vec::new();
    for file in tree.entries() {
        let Some(fields) = plans.remove(file.path().as_str()) else {
            entries.push(file.clone());
            continue;
        };
        let replacement = apply_file(file, fields, options, &languages)
            .map_err(|error| format!("{}: {error}", file.path().as_str()))?;
        changed.push(file.path().clone());
        entries.push(replacement);
    }
    if !plans.is_empty() {
        return Err("translation plan refers to missing files".into());
    }
    Ok(XmlTranslation {
        tree: SourceTree::new(entries).map_err(|error| error.to_string())?,
        changed,
        inventory,
    })
}

/// Validate the same language registrations for previews and writes.
pub fn validate_interface_languages(
    tree: &SourceTree,
    base: Option<&SourceTree>,
    options: &PreviewOptions<'_>,
) -> Result<(), String> {
    interface_languages(tree, base, options).map(drop)
}

fn interface_languages(
    tree: &SourceTree,
    base: Option<&SourceTree>,
    options: &PreviewOptions<'_>,
) -> Result<BTreeMap<String, String>, String> {
    let mut languages = registered_interface_languages(tree, options.format)?;
    if let Some(base) = base {
        for (code, name) in registered_interface_languages(base, options.format)? {
            languages.entry(code).or_insert(name);
        }
    }
    for target in options.target_languages {
        if !languages.contains_key(&target.to_ascii_lowercase()) {
            return Err(format!(
                "target language {target:?} has no registered Language object in the configuration or its supplied base"
            ));
        }
    }
    Ok(languages)
}

fn registered_interface_languages(
    tree: &SourceTree,
    format: TranslationSourceFormat,
) -> Result<BTreeMap<String, String>, String> {
    let mut languages = registered_languages(tree, format)?;
    if format != TranslationSourceFormat::Edt {
        return Ok(languages);
    }
    for file in tree.entries() {
        let path = file.path().as_str();
        let Some((directory, file_name)) = path
            .strip_prefix("src/Languages/")
            .and_then(|relative| relative.split_once('/'))
        else {
            continue;
        };
        if file_name.strip_suffix(".tlx") != Some(directory) {
            continue;
        }
        let document =
            XmlReader::from_slice(file.bytes()).map_err(|error| format!("{path}: {error}"))?;
        let root = document.root();
        let prefix = root.name().prefix();
        let has_language_namespace = prefix.is_some() && root.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if Some(name.as_str()) == prefix)
                && attribute.value() == "http://1c.ru/langtool/v8/dt/lang/model"
        });
        let uuid = root
            .attributes()
            .iter()
            .find_map(|attribute| match attribute.kind() {
                AttributeKind::Ordinary(name) if name.raw() == "uuid" => Some(attribute.value()),
                _ => None,
            });
        if root.name().local() != "V8TranslateLanguage"
            || !has_language_namespace
            || root.attributes().iter().any(|attribute| {
                matches!(attribute.kind(), AttributeKind::Namespace(None))
                    && !attribute.value().is_empty()
            })
            || !uuid.is_some_and(|uuid| ObjectUuid::parse(uuid).is_ok())
        {
            return Err(format!(
                "{path}: invalid EDT translation language descriptor"
            ));
        }
        let property = |name: &str| -> Result<String, String> {
            let mut values = children(root).filter(|element| element.name().local() == name);
            let value = values
                .next()
                .ok_or_else(|| format!("{path}: missing {name}"))?;
            if values.next().is_some()
                || value.name().prefix().is_some()
                || !value.attributes().is_empty()
            {
                return Err(format!("{path}: invalid {name}"));
            }
            leaf_text(value).map_err(|error| format!("{path}: {error}"))
        };
        if property("option")? != "INTERFACE_ONLY" {
            continue;
        }
        let name = property("name")?;
        let code = property("languageCode")?.trim().to_ascii_lowercase();
        if directory != name || !crate::language_code(&code) {
            return Err(format!("{path}: invalid translation language name or code"));
        }
        if languages
            .get(&code)
            .is_some_and(|existing| *existing != name)
        {
            return Err(format!(
                "{path}: conflicting registration for language {code}"
            ));
        }
        languages.insert(code, name);
    }
    Ok(languages)
}

pub(crate) fn registered_languages(
    tree: &SourceTree,
    format: TranslationSourceFormat,
) -> Result<BTreeMap<String, String>, String> {
    let config_path = match format {
        TranslationSourceFormat::Edt => "src/Configuration/Configuration.mdo",
        TranslationSourceFormat::DesignerXml => "Configuration.xml",
    };
    let read = |path: &str| {
        let file = tree
            .entries()
            .binary_search_by(|file| file.path().as_str().cmp(path))
            .ok()
            .map(|index| &tree.entries()[index])
            .ok_or_else(|| format!("missing language registration source {path}"))?;
        XmlReader::from_slice(file.bytes()).map_err(|error| format!("{path}: {error}"))
    };
    let config = read(config_path)?;
    let mut codes = BTreeMap::new();
    match format {
        TranslationSourceFormat::Edt => {
            if config.root().name().local() != "Configuration" {
                return Err(format!("{config_path}: expected Configuration"));
            }
            for language in
                children(config.root()).filter(|item| item.name().local() == "languages")
            {
                if let Some(code) = child(language, "languageCode") {
                    let code = leaf_text(code)?.trim().to_ascii_lowercase();
                    let name = child(language, "name")
                        .map(leaf_text)
                        .transpose()?
                        .unwrap_or_else(|| code.clone());
                    codes.insert(code, name);
                }
            }
        }
        TranslationSourceFormat::DesignerXml => {
            let configuration = child(config.root(), "Configuration")
                .ok_or_else(|| format!("{config_path}: expected Configuration"))?;
            if let Some(objects) = child(configuration, "ChildObjects") {
                for language in children(objects).filter(|item| item.name().local() == "Language") {
                    let name = leaf_text(language)?;
                    let path = SourcePath::new(format!("Languages/{name}.xml"))
                        .map_err(|error| error.to_string())?;
                    let document = read(path.as_str())?;
                    let description = child(document.root(), "Language").ok_or_else(|| {
                        format!("{}: expected Language descriptor", path.as_str())
                    })?;
                    if let Some(code) = child(description, "Properties")
                        .and_then(|properties| child(properties, "LanguageCode"))
                    {
                        codes.insert(leaf_text(code)?.trim().to_ascii_lowercase(), name);
                    }
                }
            }
        }
    }
    Ok(codes)
}

fn apply_file(
    file: &SourceEntry,
    mut fields: FieldEdits<'_>,
    options: &PreviewOptions<'_>,
    languages: &BTreeMap<String, String>,
) -> Result<SourceEntry, String> {
    let resource = translation_resource(options.format, options.owners[0], file.path())
        .map_err(|error| error.to_string())?
        .ok_or("missing XML dictionary address")?;
    let document = XmlReader::from_slice(file.bytes()).map_err(|error| error.to_string())?;
    let root = document.root();
    if resource.kind == TranslationResourceKind::Template {
        let translated = apply_template(root, &mut fields, options, languages)?;
        return write_file(file, &document, translated, &fields);
    }
    let properties = match resource.kind {
        TranslationResourceKind::Metadata => Some(metadata_properties(root, options.format)?),
        TranslationResourceKind::Form => None,
        _ => return Err("expected XML translation resource".into()),
    };
    let translated = rewrite(root, |node, parent, output| {
        let prefix = if let Some(properties) = properties {
            if std::ptr::eq(node, properties) {
                resource.key_prefix.clone()
            } else if options.format == TranslationSourceFormat::Edt
                && parent.is_some_and(|parent| std::ptr::eq(parent, properties))
            {
                let Some(prefix) = nested_edt_metadata_prefix(node)? else {
                    return Ok(());
                };
                Some(prefix)
            } else {
                return Ok(());
            }
        } else if let Some(parent) = parent {
            let Some(prefix) = form_member(options.format, parent, node)? else {
                return Ok(());
            };
            Some(prefix)
        } else {
            None
        };
        for field in children(node).filter_map(|field| canonical_field(field.name().local())) {
            let Some(edits) = fields.remove(field_key(field, prefix.as_deref()).as_str()) else {
                continue;
            };
            update_field(output, field, options, &edits)?;
        }
        Ok(())
    })?;
    write_file(file, &document, translated, &fields)
}

fn write_file(
    file: &SourceEntry,
    document: &ibcmd_xml::XmlDocument,
    translated: XmlElement,
    fields: &FieldEdits<'_>,
) -> Result<SourceEntry, String> {
    if let Some((key, _)) = fields.first_key_value() {
        return Err(format!("localized property disappeared: {key}"));
    }
    let bytes = XmlWriter::to_vec_with_policy(
        &document.with_root(translated),
        LexicalPolicy::Preserve,
        SourceOperationPolicy::Source,
    )
    .map_err(|error| error.to_string())?;
    SourceEntry::from_bytes(file.path().clone(), bytes).map_err(|error| error.to_string())
}

fn apply_template(
    root: &XmlElement,
    edits: &mut FieldEdits<'_>,
    options: &PreviewOptions<'_>,
    languages: &BTreeMap<String, String>,
) -> Result<XmlElement, String> {
    let template = template::fields(root).map_err(|error| error.to_string())?;
    let fields = template
        .fields
        .into_iter()
        .map(|(key, property)| (std::ptr::from_ref(property.element), (key, property.scope)))
        .collect::<BTreeMap<_, _>>();
    let settings = template
        .spreadsheet
        .as_ref()
        .map(|sheet| {
            sheet
                .child(MXL_NAMESPACE, "languageSettings")
                .ok_or("localized spreadsheet is missing language settings")
        })
        .transpose()?;
    let missing_languages = if let Some(settings) = &settings {
        let registered = settings
            .children(MXL_NAMESPACE)
            .filter(|item| item.element.name().local() == "languageInfo")
            .filter_map(|item| item.child(MXL_NAMESPACE, "id"))
            .map(|id| leaf_text(id.element).map(|value| value.to_ascii_lowercase()))
            .collect::<Result<BTreeSet<_>, _>>()?;
        edits
            .values()
            .flatten()
            .map(|(language, _)| *language)
            .filter(|language| !registered.contains(*language))
            .collect::<BTreeSet<_>>()
    } else {
        BTreeSet::new()
    };
    rewrite(root, |node, _, output| {
        if let Some((key, scope)) = fields.get(&std::ptr::from_ref(node))
            && let Some(targets) = edits.remove(key.as_str())
        {
            update_pairs(
                output,
                |item| {
                    item.name().local() == "item" && scope.matches(item, Some(DESIGNER_DATA_CORE))
                },
                ("lang", "content"),
                options.source_language,
                &targets,
            )?;
        }
        if !missing_languages.is_empty()
            && let Some(settings) = &settings
            && std::ptr::eq(node, settings.element)
        {
            let prototype = settings
                .child(MXL_NAMESPACE, "languageInfo")
                .ok_or("spreadsheet language settings have no language descriptor")?;
            let mut position = output
                .iter()
                .rposition(|node| {
                    matches!(
                        node,
                        XmlNode::Element(element)
                            if element.name().local() == "languageInfo"
                                && settings.scope.matches(element, Some(MXL_NAMESPACE))
                    )
                })
                .ok_or("spreadsheet language settings have no language descriptor")?;
            for &code in &missing_languages {
                let name = languages
                    .get(code)
                    .ok_or("spreadsheet language is not registered")?;
                let mut properties = prototype.element.children().to_vec();
                for property in properties.iter_mut().filter_map(as_element_mut) {
                    if !prototype.scope.matches(property, Some(MXL_NAMESPACE)) {
                        continue;
                    }
                    let value = match property.name().local() {
                        "id" => code,
                        "code" | "description" => name.as_str(),
                        _ => continue,
                    };
                    *property = with_text(property, value);
                }
                let language = prototype.element.with_children(properties);
                position = insert_after(output, position, language);
            }
        }
        Ok(())
    })
}

pub(crate) fn rewrite(
    root: &XmlElement,
    mut transform: impl FnMut(&XmlElement, Option<&XmlElement>, &mut Vec<XmlNode>) -> Result<(), String>,
) -> Result<XmlElement, String> {
    struct Frame<'a> {
        element: &'a XmlElement,
        remaining: std::slice::Iter<'a, XmlNode>,
        output: Vec<XmlNode>,
    }
    impl<'a> Frame<'a> {
        fn new(element: &'a XmlElement) -> Self {
            Self {
                element,
                remaining: element.children().iter(),
                output: Vec::with_capacity(element.children().len()),
            }
        }
    }
    let mut stack = vec![Frame::new(root)];
    loop {
        match stack.last_mut().expect("root frame").remaining.next() {
            Some(XmlNode::Element(child)) => stack.push(Frame::new(child)),
            Some(node) => stack
                .last_mut()
                .expect("parent frame")
                .output
                .push(node.clone()),
            None => {
                let mut frame = stack.pop().expect("completed frame");
                transform(
                    frame.element,
                    stack.last().map(|parent| parent.element),
                    &mut frame.output,
                )?;
                let translated = frame.element.with_children(frame.output);
                let Some(parent) = stack.last_mut() else {
                    return Ok(translated);
                };
                parent.output.push(XmlNode::Element(translated));
            }
        }
    }
}

fn update_field(
    nodes: &mut Vec<XmlNode>,
    name: &str,
    options: &PreviewOptions<'_>,
    edits: &[(&str, &str)],
) -> Result<(), String> {
    let matches = |element: &XmlElement| canonical_field(element.name().local()) == Some(name);
    match options.format {
        TranslationSourceFormat::Edt => update_pairs(
            nodes,
            matches,
            ("key", "value"),
            options.source_language,
            edits,
        ),
        TranslationSourceFormat::DesignerXml => {
            let field = nodes
                .iter_mut()
                .filter_map(as_element_mut)
                .find(|field| matches(field))
                .ok_or("missing localized property")?;
            let mut items = field.children().to_vec();
            update_pairs(
                &mut items,
                |item| item.name().local() == "item",
                ("lang", "content"),
                options.source_language,
                edits,
            )?;
            *field = field.with_children(items);
            Ok(())
        }
    }
}

fn update_pairs(
    nodes: &mut Vec<XmlNode>,
    is_pair: impl Fn(&XmlElement) -> bool,
    (lang_tag, text_tag): (&str, &str),
    source: &str,
    edits: &[(&str, &str)],
) -> Result<(), String> {
    let mut positions = BTreeMap::new();
    let mut last = None;
    for (index, node) in nodes.iter().enumerate() {
        if let XmlNode::Element(pair) = node
            && is_pair(pair)
        {
            last = Some(index);
            if let Some(language) = child(pair, lang_tag) {
                positions.insert(leaf_text(language)?.trim().to_ascii_lowercase(), index);
            }
        }
    }
    let Some(mut last) = last else {
        return Err("missing localized language entries".into());
    };
    let prototype = positions
        .get(&source.to_ascii_lowercase())
        .ok_or("missing original language entry")?;
    let prototype = as_element_mut(&mut nodes[*prototype])
        .expect("language entry index points to an element")
        .clone();
    let mut additions = Vec::new();
    for &(lang, value) in edits {
        if let Some(index) = positions.get(lang) {
            let pair = as_element_mut(&mut nodes[*index]).expect("language entry index");
            *pair = replace_pair_text(pair, None, lang_tag, text_tag, value);
        } else {
            additions.push(replace_pair_text(
                &prototype,
                Some(lang),
                lang_tag,
                text_tag,
                value,
            ));
        }
    }
    for pair in additions {
        last = insert_after(nodes, last, pair);
    }
    Ok(())
}

fn insert_after(nodes: &mut Vec<XmlNode>, mut position: usize, element: XmlElement) -> usize {
    if let Some(previous) = position.checked_sub(1)
        && matches!(&nodes[previous], XmlNode::Text(text) if text.value().trim().is_empty())
    {
        position += 1;
        nodes.insert(position, nodes[previous].clone());
    }
    position += 1;
    nodes.insert(position, XmlNode::Element(element));
    position
}

fn replace_pair_text(
    pair: &XmlElement,
    language: Option<&str>,
    lang_tag: &str,
    text_tag: &str,
    value: &str,
) -> XmlElement {
    let mut nodes = pair.children().to_vec();
    for node in nodes.iter_mut().filter_map(as_element_mut) {
        let replacement = match node.name().local() {
            tag if tag == text_tag => Some(value),
            tag if tag == lang_tag => language,
            _ => None,
        };
        if let Some(text) = replacement {
            *node = with_text(node, text);
        }
    }
    pair.with_children(nodes)
}

fn with_text(node: &XmlElement, text: &str) -> XmlElement {
    let mut children = node.children().to_vec();
    let first = children
        .iter()
        .position(|node| matches!(node, XmlNode::Text(_) | XmlNode::CData(_)))
        .unwrap_or(0);
    children.retain(|node| !matches!(node, XmlNode::Text(_) | XmlNode::CData(_)));
    children.insert(first, XmlNode::Text(XmlText::new(text)));
    node.with_children(children)
}

fn as_element_mut(node: &mut XmlNode) -> Option<&mut XmlElement> {
    match node {
        XmlNode::Element(element) => Some(element),
        _ => None,
    }
}
