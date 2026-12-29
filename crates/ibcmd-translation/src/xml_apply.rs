use crate::inventory::{
    DESIGNER_DATA_CORE, NamespaceScope, canonical_field, child, children,
    edt_form_nested_properties, edt_metadata_field, edt_metadata_members, field_key, form_member,
    leaf_text, metadata_properties, preview_selected_with_fallbacks, xml_template_fields,
};
use crate::template::{self, MXL_NAMESPACE};
use crate::{DictionaryProject, Domain, Inventory, PreviewOptions, PreviewStatus};
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_edt::{TranslationResourceKind, TranslationSourceFormat, translation_resource};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use ibcmd_xml::{LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlText, XmlWriter};
use std::collections::{BTreeMap, BTreeSet};

pub struct XmlTranslation {
    pub tree: SourceTree,
    pub changed: Vec<SourcePath>,
    pub inventory: Inventory,
}

type LocalizedEdits<'a> = Vec<(&'a str, Option<&'a str>)>;
type FieldEdits<'a> = BTreeMap<&'a str, LocalizedEdits<'a>>;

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
    let (mut inventory, mut source_fallbacks, spreadsheets) =
        preview_selected_with_fallbacks(tree, projects, options, None, |kind| {
            kind != TranslationResourceKind::Module
        })?;
    let languages = interface_languages(tree, base, options)?;
    let inherited_orders = if let Some(base) = base {
        crate::form_translation_authority::apply(
            tree,
            base,
            options,
            &mut inventory,
            &mut source_fallbacks,
        )
    } else {
        BTreeMap::new()
    };

    let mut plans: BTreeMap<&str, FieldEdits<'_>> = BTreeMap::new();
    for path in &spreadsheets {
        plans.entry(path.as_str()).or_default();
    }
    for edit in &inventory.entries {
        match edit.status {
            PreviewStatus::Translated | PreviewStatus::Cleared => {
                let (Some(key), Some(lang)) = (
                    edit.location.key.as_deref(),
                    edit.target_language.as_deref(),
                ) else {
                    return Err("incomplete translation plan".into());
                };
                let value = edit.value.as_deref();
                if (edit.status == PreviewStatus::Translated) != value.is_some() {
                    return Err("inconsistent translation plan action".into());
                }
                plans
                    .entry(&edit.location.source_path)
                    .or_default()
                    .entry(key)
                    .or_default()
                    .push((lang, value));
            }
            PreviewStatus::Conflict
            | PreviewStatus::ReadError
            | PreviewStatus::InvalidTranslation => {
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

    if options.format == TranslationSourceFormat::Edt {
        // Language Tool applies dictionary translations first (sorted by
        // language name) and fills missing languages from the inline source in
        // a second pass. Inherited base-form properties keep the exact language
        // order from the owning base form.
        let language_name = |code: &str| {
            languages
                .get(code)
                .map_or("", |language| language.name.as_str())
        };
        for (&source_path, fields) in &mut plans {
            for (&key, edits) in fields.iter_mut() {
                let inherited = inherited_orders.get(&(source_path.to_owned(), key.to_owned()));
                edits.sort_by(|(left, _), (right, _)| {
                    let order_key = |lang: &str| {
                        let inherited_rank = inherited
                            .and_then(|order| order.iter().position(|item| item == lang))
                            .unwrap_or(usize::MAX);
                        let fallback = usize::from(source_fallbacks.contains(&(
                            source_path.to_owned(),
                            key.to_owned(),
                            lang.to_owned(),
                        )));
                        (inherited_rank, fallback)
                    };
                    order_key(left).cmp(&order_key(right)).then_with(|| {
                        language_name(left)
                            .encode_utf16()
                            .cmp(language_name(right).encode_utf16())
                    })
                });
            }
        }
    }

    let mut entries = Vec::with_capacity(tree.entries().len());
    let mut changed = Vec::new();
    for file in tree.entries() {
        let Some(fields) = plans.remove(file.path().as_str()) else {
            entries.push(file.clone());
            continue;
        };
        let replacement = apply_file(file, fields, options, &languages, &source_fallbacks)
            .map_err(|error| format!("{}: {error}", file.path().as_str()))?;
        if replacement.bytes() != file.bytes() {
            changed.push(file.path().clone());
        }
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

struct RegisteredLanguage {
    name: String,
    presentation: String,
}

fn interface_languages(
    tree: &SourceTree,
    base: Option<&SourceTree>,
    options: &PreviewOptions<'_>,
) -> Result<BTreeMap<String, RegisteredLanguage>, String> {
    let mut languages = language_definitions(tree, options.format)?;
    if let Some(base) = base {
        for (code, language) in language_definitions(base, options.format)? {
            languages.entry(code).or_insert(language);
        }
    }
    for target in options.target_languages {
        if !languages.contains_key(&target.to_ascii_lowercase()) {
            return Err(format!(
                "target language {target:?} has no registered Language object in the configuration or its supplied base; when using --dictionary-project, check src/Languages/<Name>/<Name>.tlx and its languageCode"
            ));
        }
    }
    Ok(languages)
}

pub fn registered_languages(
    tree: &SourceTree,
    format: TranslationSourceFormat,
) -> Result<BTreeMap<String, String>, String> {
    Ok(language_definitions(tree, format)?
        .into_iter()
        .map(|(code, language)| (code, language.name))
        .collect())
}

fn language_definitions(
    tree: &SourceTree,
    format: TranslationSourceFormat,
) -> Result<BTreeMap<String, RegisteredLanguage>, String> {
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
                    let mut presentation = String::new();
                    // The imported TLX's presentation is its synonym in the language's own code.
                    for synonym in
                        children(language).filter(|item| item.name().local() == "synonym")
                    {
                        if let Some(key) = child(synonym, "key")
                            && leaf_text(key)?.trim().eq_ignore_ascii_case(&code)
                        {
                            presentation = child(synonym, "value")
                                .map(leaf_text)
                                .transpose()?
                                .unwrap_or_default();
                            break;
                        }
                    }
                    codes.insert(code, RegisteredLanguage { name, presentation });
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
                        codes.insert(
                            leaf_text(code)?.trim().to_ascii_lowercase(),
                            RegisteredLanguage {
                                presentation: name.clone(),
                                name,
                            },
                        );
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
    languages: &BTreeMap<String, RegisteredLanguage>,
    source_fallbacks: &crate::inventory::SourceFallbacks,
) -> Result<SourceEntry, String> {
    let resource = translation_resource(options.format, options.owners[0], file.path())
        .map_err(|error| error.to_string())?
        .ok_or("missing XML dictionary address")?;
    let document = XmlReader::from_slice(file.bytes()).map_err(|error| error.to_string())?;
    let root = document.root();
    if matches!(
        resource.kind,
        TranslationResourceKind::Template | TranslationResourceKind::Flowchart
    ) {
        let template = xml_template_fields(root, &resource).map_err(|error| error.to_string())?;
        let translated = apply_template(
            root,
            template,
            &mut fields,
            options,
            languages,
            |key, lang| {
                source_fallbacks.contains(&(
                    file.path().as_str().to_owned(),
                    key.to_owned(),
                    lang.to_owned(),
                ))
            },
        )?;
        return write_file(file, &document, translated, &fields);
    }
    let properties = match resource.kind {
        TranslationResourceKind::Metadata => Some(metadata_properties(root, options.format)?),
        TranslationResourceKind::Form => None,
        _ => return Err("expected XML translation resource".into()),
    };
    let (metadata_scope, metadata_members) = if let Some(properties) =
        properties.filter(|_| options.format == TranslationSourceFormat::Edt)
    {
        (
            Some(NamespaceScope::default().with_element(properties)),
            edt_metadata_members(properties)?
                .into_iter()
                .map(|member| (std::ptr::from_ref(member.element), member))
                .collect::<BTreeMap<_, _>>(),
        )
    } else {
        (None, BTreeMap::new())
    };
    let mut nested = BTreeMap::<_, Vec<_>>::new();
    if resource.kind == TranslationResourceKind::Form
        && options.format == TranslationSourceFormat::Edt
    {
        for property in edt_form_nested_properties(root)? {
            nested
                .entry(std::ptr::from_ref(property.parent))
                .or_default()
                .push(property);
        }
    }
    let mut applied = BTreeSet::new();
    let skip_base_form =
        properties.is_none() && options.format == TranslationSourceFormat::DesignerXml;
    let translated = rewrite_with_skip(
        root,
        |node, parent| {
            skip_base_form
                && parent.is_some_and(|p| std::ptr::eq(p, root))
                && node.name().local() == "BaseForm"
        },
        |node, parent, output| {
            if let Some(properties) = nested.get(&std::ptr::from_ref(node)) {
                for property in properties {
                    if let Some(edits) = fields.get(property.key.as_str()) {
                        update_pairs(
                            output,
                            |element| {
                                element.name().local() == property.tag
                                    && property.scope.matches(element, None)
                            },
                            ("key", "value"),
                            options.source_language,
                            edits,
                        )?;
                        applied.insert(property.key.as_str());
                    }
                }
            }
            let (prefix, scope) = if let Some(properties) = properties {
                if std::ptr::eq(node, properties) {
                    (resource.key_prefix.clone(), metadata_scope.as_ref())
                } else if let Some(member) = metadata_members.get(&std::ptr::from_ref(node)) {
                    (Some(member.prefix.clone()), Some(&member.scope))
                } else {
                    return Ok(());
                }
            } else if let Some(parent) = parent {
                let Some(prefix) = form_member(options.format, parent, node)? else {
                    return Ok(());
                };
                (Some(prefix), None)
            } else {
                (None, None)
            };
            let field_name = |field: &XmlElement| match scope {
                Some(scope) => edt_metadata_field(field, scope),
                None => canonical_field(field.name().local()),
            };
            if node.name().local() == "languages"
                && let Some(scope) = scope
                && let Some(edits) = fields.remove(field_key("Synonym", prefix.as_deref()).as_str())
            {
                update_language_synonyms(output, scope, &edits)?;
            }
            for field in children(node).filter_map(field_name) {
                let Some(edits) = fields.remove(field_key(field, prefix.as_deref()).as_str())
                else {
                    continue;
                };
                update_field(
                    output,
                    |element| field_name(element) == Some(field),
                    options,
                    &edits,
                )?;
            }
            Ok(())
        },
    )?;
    fields.retain(|key, _| !applied.contains(key));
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
    // EDT flowcharts use CRLF even inside multiline text from dictionaries.
    let bytes = if file.path().as_str().ends_with("/Flowchart.scheme") {
        String::from_utf8(bytes)
            .map_err(|error| error.to_string())?
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
            .into_bytes()
    } else {
        bytes
    };
    SourceEntry::from_bytes(file.path().clone(), bytes).map_err(|error| error.to_string())
}

fn apply_template(
    root: &XmlElement,
    template: template::TemplateFields<'_>,
    edits: &mut FieldEdits<'_>,
    options: &PreviewOptions<'_>,
    languages: &BTreeMap<String, RegisteredLanguage>,
    is_fallback: impl Fn(&str, &str) -> bool,
) -> Result<XmlElement, String> {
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
    let mut missing_languages = if let Some(settings) = &settings {
        let registered = settings
            .children(MXL_NAMESPACE)
            .filter(|item| item.element.name().local() == "languageInfo")
            .filter_map(|item| item.child(MXL_NAMESPACE, "id"))
            .map(|id| leaf_text(id.element).map(|value| value.to_ascii_lowercase()))
            .collect::<Result<BTreeSet<_>, _>>()?;
        edits
            .values()
            .flatten()
            .filter_map(|(language, value)| value.map(|_| *language))
            .chain(languages.keys().map(String::as_str).filter(|code| {
                options.format == TranslationSourceFormat::Edt
                    && options
                        .target_languages
                        .iter()
                        .any(|t| t.eq_ignore_ascii_case(code))
            }))
            .filter(|language| !registered.contains(*language))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if options.format == TranslationSourceFormat::Edt {
        // MoxelLoadingPostprocessor appends new descriptors in Java HashMap
        // iteration order after collecting the target languages by code.
        let count = options.target_languages.len();
        let name = |code: &str| {
            languages
                .get(code)
                .map_or("", |language| language.name.as_str())
        };
        missing_languages.sort_by(|left, right| {
            edt_language_bucket(left, count)
                .cmp(&edt_language_bucket(right, count))
                .then_with(|| name(left).encode_utf16().cmp(name(right).encode_utf16()))
        });
    }
    let mut applied = BTreeSet::new();
    let translated = rewrite(root, |node, _, output| {
        if matches!(node.name().local(), "expression" | "presentationExpression")
            && let Some((prefix, _)) = fields.get(&std::ptr::from_ref(node))
        {
            let mut text = leaf_text(node)?;
            let literals = crate::bsl::expression_literals(&text, prefix, options.source_language);
            let mut modified = false;
            for literal in literals.into_iter().rev() {
                let Some((&key, targets)) = edits.get_key_value(literal.key.as_str()) else {
                    continue;
                };
                let mut variants = literal.variants;
                let mut changed = false;
                for &(language, value) in targets {
                    if let Some(value) = value {
                        if variants.get(language).is_some_and(|old| {
                            old == value || !old.is_empty() && is_fallback(key, language)
                        }) {
                            continue;
                        }
                        variants.insert(language.to_owned(), value.to_owned());
                        changed = true;
                    } else {
                        changed |= variants.remove(language).is_some();
                    }
                }
                if !changed {
                    continue;
                }
                // DCS expressions keep translations on a single line.
                let mut values: Vec<_> = variants.into_iter().collect();
                let count = values.len();
                values.sort_by_key(|(code, _)| edt_language_bucket(code, count));
                let encoded = values
                    .into_iter()
                    .map(|(code, value)| {
                        format!(
                            "{code} = '{}'",
                            value.replace('\'', "''").replace('"', "\"\"")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                text.replace_range(literal.span, &format!("\"{encoded}\""));
                applied.insert(key);
                modified = true;
            }
            if modified {
                output.clear();
                output.push(XmlNode::Text(XmlText::new(text)));
            }
            return Ok(());
        }
        if let Some((key, scope)) = fields.get(&std::ptr::from_ref(node))
            && let Some(targets) = edits.get(key.as_str())
        {
            if key.starts_with("Formats.") && children(node).next().is_none() {
                let prefix = scope
                    .prefix_for(DESIGNER_DATA_CORE)
                    .ok_or("spreadsheet format has no data core namespace")?;
                for &(language, value) in targets {
                    if let Some(value) = value {
                        output.push(XmlNode::Element(localized_pair(
                            &format!("{prefix}:item"),
                            &format!("{prefix}:lang"),
                            &format!("{prefix}:content"),
                            language,
                            value,
                        )?));
                    }
                }
            } else {
                let is_item = |item: &XmlElement| {
                    item.name().local() == "item" && scope.matches(item, Some(DESIGNER_DATA_CORE))
                };
                // A format may contain only the output of a previous language import.
                let prototype = if key.starts_with("Formats.") {
                    children(node)
                        .find(|item| is_item(item))
                        .and_then(|item| child(item, "lang"))
                        .map(leaf_text)
                        .transpose()?
                } else {
                    None
                };
                update_pairs(
                    output,
                    is_item,
                    ("lang", "content"),
                    prototype.as_deref().unwrap_or(options.source_language),
                    targets,
                )?;
            }
            // Removing the last language leaves no content. Keep the empty
            // value rather than preserving the old entries' indentation.
            if output.iter().all(|node| {
                matches!(node, XmlNode::Text(text) if text.value().bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n')))
            }) {
                output.clear();
            }
            applied.insert(key.as_str());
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
                let language = languages
                    .get(code)
                    .ok_or("spreadsheet language is not registered")?;
                let mut properties = prototype.element.children().to_vec();
                if options.format == TranslationSourceFormat::Edt
                    && prototype.child(MXL_NAMESPACE, "description").is_none()
                {
                    let name = prototype.element.name().prefix().map_or_else(
                        || "description".to_owned(),
                        |prefix| format!("{prefix}:description"),
                    );
                    properties.push(XmlNode::Element(XmlElement::with_parts(
                        QName::new(name)?,
                        Vec::new(),
                        Vec::new(),
                    )));
                }
                for property in properties.iter_mut().filter_map(as_element_mut) {
                    if !prototype.scope.matches(property, Some(MXL_NAMESPACE)) {
                        continue;
                    }
                    let value = match property.name().local() {
                        "id" => code,
                        "code" => language.name.as_str(),
                        "description" => language.presentation.as_str(),
                        _ => continue,
                    };
                    *property = if property.name().local() == "description" && value.is_empty() {
                        property.with_children(Vec::new())
                    } else {
                        with_text(property, value)
                    };
                }
                let language = prototype.element.with_children(properties);
                position = insert_after(output, position, language);
            }
        }
        Ok(())
    })?;
    edits.retain(|key, _| !applied.contains(key));
    Ok(translated)
}

fn edt_language_bucket(code: &str, count: usize) -> usize {
    // Java's default table starts at 16 buckets and grows at a 0.75 load.
    let capacity = count
        .saturating_mul(4)
        .div_ceil(3)
        .next_power_of_two()
        .max(16);
    let hash = code.encode_utf16().fold(0u32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(u32::from(unit))
    });
    ((hash ^ (hash >> 16)) as usize) & (capacity - 1)
}

pub(crate) fn rewrite(
    root: &XmlElement,
    transform: impl FnMut(&XmlElement, Option<&XmlElement>, &mut Vec<XmlNode>) -> Result<(), String>,
) -> Result<XmlElement, String> {
    rewrite_with_skip(root, |_, _| false, transform)
}

fn rewrite_with_skip(
    root: &XmlElement,
    skip: impl Fn(&XmlElement, Option<&XmlElement>) -> bool,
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
        let next = stack.last_mut().expect("root frame").remaining.next();
        match next {
            Some(XmlNode::Element(child)) => {
                let parent_el = stack.last().expect("parent frame").element;
                if skip(child, Some(parent_el)) {
                    stack
                        .last_mut()
                        .expect("parent frame")
                        .output
                        .push(XmlNode::Element(child.clone()));
                } else {
                    stack.push(Frame::new(child));
                }
            }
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
    matches: impl Fn(&XmlElement) -> bool,
    options: &PreviewOptions<'_>,
    edits: &[(&str, Option<&str>)],
) -> Result<(), String> {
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

fn localized_pair(
    name: &str,
    lang_tag: &str,
    value_tag: &str,
    language: &str,
    value: &str,
) -> Result<XmlElement, String> {
    let mut fields = Vec::new();
    for (tag, text) in [(lang_tag, language), (value_tag, value)] {
        fields.push(XmlNode::Element(XmlElement::with_parts(
            QName::new(tag)?,
            Vec::new(),
            vec![XmlNode::Text(XmlText::new(text))],
        )));
    }
    Ok(XmlElement::with_parts(
        QName::new(name)?,
        Vec::new(),
        fields,
    ))
}

// A TLX descriptor may supply only a translated synonym or omit the map entirely.
fn update_language_synonyms(
    nodes: &mut Vec<XmlNode>,
    scope: &NamespaceScope<'_>,
    edits: &[(&str, Option<&str>)],
) -> Result<(), String> {
    let synonym = |field: &XmlElement| edt_metadata_field(field, scope) == Some("Synonym");
    if let Some(key) = nodes.iter().find_map(|node| match node {
        XmlNode::Element(field) if synonym(field) => child(field, "key"),
        _ => None,
    }) {
        let prototype = leaf_text(key)?;
        return update_pairs(nodes, synonym, ("key", "value"), &prototype, edits);
    }
    let mut position = nodes
        .iter()
        .position(|node| matches!(node, XmlNode::Element(field) if field.name().raw() == "name"))
        .ok_or("language descriptor has no name")?;
    for &(language, value) in edits {
        if let Some(value) = value {
            let pair = localized_pair("synonym", "key", "value", language, value)?;
            position = insert_after(nodes, position, pair);
        }
    }
    Ok(())
}

fn update_pairs(
    nodes: &mut Vec<XmlNode>,
    is_pair: impl Fn(&XmlElement) -> bool,
    (lang_tag, text_tag): (&str, &str),
    source: &str,
    edits: &[(&str, Option<&str>)],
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
        .and_then(|index| as_element_mut(&mut nodes[*index]))
        .cloned();
    let mut additions = Vec::new();
    let mut removals = Vec::new();
    for &(lang, value) in edits {
        match (positions.get(lang), value) {
            (Some(index), Some(value)) => {
                let pair = as_element_mut(&mut nodes[*index]).expect("language entry index");
                *pair = replace_pair_text(pair, None, lang_tag, text_tag, value);
            }
            (Some(index), None) => removals.push(*index),
            (None, Some(value)) => additions.push(replace_pair_text(
                prototype
                    .as_ref()
                    .ok_or("missing original language entry")?,
                Some(lang),
                lang_tag,
                text_tag,
                value,
            )),
            (None, None) => (),
        }
    }
    for pair in additions {
        last = insert_after(nodes, last, pair);
    }
    removals.sort_unstable_by(|left, right| right.cmp(left));
    for index in removals {
        nodes.remove(index);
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
