use crate::template::{self, TemplateProblem};
use crate::{
    DictionaryProject, Domain, InterfacePart, InterfaceSelection, KeyCase, Lookup, NstrOptions,
    NstrPlaceholderPolicy, NstrStatus, Outcome, Storage, TranslationEntry, preview_nstr, resolve,
};
use ibcmd_edt::{
    TranslationResource, TranslationResourceKind, TranslationSourceFormat, nested_form_key_prefix,
    nested_template_key_prefix, translation_resources,
};
use ibcmd_xml::source_tree::{SourceEntry, SourceKind, SourcePath, SourceTree};
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

pub(crate) const DESIGNER_DATA_CORE: &str = "http://v8.1c.ru/8.1/data/core";

const NESTED_METADATA_SCOPES: &[(&str, &str)] = &[("Form.", "Forms"), ("Template.", "Templates")];

pub struct PreviewOptions<'a> {
    pub format: TranslationSourceFormat,
    /// The source owner, followed by any explicitly inherited owners.
    pub owners: &'a [&'a str],
    pub domain: Domain,
    pub source_language: &'a str,
    pub target_languages: &'a [&'a str],
    pub storages: &'a [Storage],
    pub key_case: KeyCase,
    pub placeholder_policy: NstrPlaceholderPolicy,
    /// Logical resource or nested-object prefixes. An empty slice inventories the entire tree.
    pub scopes: &'a [&'a str],
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewStatus {
    Translated,
    Cleared,
    Unchanged,
    Missing,
    MissingSource,
    Empty,
    Conflict,
    Unsupported,
    ReadError,
    InvalidTranslation,
    PublicationBlocked,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct TranslationLocation {
    pub owner: String,
    pub resource: String,
    pub key: Option<String>,
    pub source_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct DictionaryLocation {
    pub path: PathBuf,
    pub line: usize,
    pub key: String,
}

impl From<&TranslationEntry> for DictionaryLocation {
    fn from(entry: &TranslationEntry) -> Self {
        Self {
            path: entry.file.clone(),
            line: entry.line,
            key: entry.key.clone(),
        }
    }
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct PreviewEntry {
    pub location: TranslationLocation,
    pub target_language: Option<String>,
    pub source: Option<String>,
    pub previous: Option<String>,
    pub value: Option<String>,
    pub status: PreviewStatus,
    pub dictionary: Vec<DictionaryLocation>,
    pub detail: Option<String>,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct Inventory {
    pub entries: Vec<PreviewEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface_parts: Option<BTreeMap<String, Vec<InterfacePart>>>,
}

impl fmt::Display for Inventory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(parts) = &self.interface_parts {
            for (language, selected) in parts {
                write!(f, "Selected interface parts [{language}]")?;
                for part in selected {
                    write!(f, " {}", part.as_str())?;
                }
                writeln!(f)?;
            }
        }
        for entry in &self.entries {
            write!(
                f,
                "{:?} {} {}",
                entry.status, entry.location.owner, entry.location.resource
            )?;
            if let Some(key) = &entry.location.key {
                write!(f, " {}", key.escape_debug())?;
            }
            write!(f, " ({}", entry.location.source_path)?;
            if let Some(line) = &entry.location.line {
                write!(f, ":{line}")?;
            }
            write!(f, ")")?;
            if let Some(lang) = &entry.target_language {
                write!(f, " [{lang}]")?;
            }
            if let Some(source) = &entry.source {
                write!(f, " source {source:?}")?;
            }
            if let Some(previous) = &entry.previous {
                write!(f, " target {previous:?}")?;
            } else if entry.source.is_some() || entry.value.is_some() {
                write!(f, " target <missing>")?;
            }
            if let Some(value) = &entry.value {
                write!(f, " -> {value:?}")?;
            }
            for origin in &entry.dictionary {
                write!(
                    f,
                    " [dictionary {:?}:{} {:?}]",
                    origin.path, origin.line, origin.key
                )?;
            }
            if let Some(detail) = &entry.detail {
                write!(f, " ({detail})")?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

/// Read a previously validated source tree. Inventory never writes to that
/// tree or to a project dictionary.
pub fn preview(
    tree: &SourceTree,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
) -> Result<Inventory, String> {
    preview_selected(tree, projects, options, None, |_| true)
}

/// Preview the captions and BSL strings selected for each requested language.
pub fn preview_interface(
    tree: &SourceTree,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
    selection: &InterfaceSelection,
) -> Result<Inventory, String> {
    if options.domain != Domain::Interface {
        return Err("interface parts require the interface domain".into());
    }
    preview_selected(tree, projects, options, Some(selection), |_| true)
}

pub(crate) fn preview_selected(
    tree: &SourceTree,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
    selection: Option<&InterfaceSelection>,
    include: impl Fn(TranslationResourceKind) -> bool,
) -> Result<Inventory, String> {
    let owner = options.owners.first().ok_or("missing translation owner")?;
    let source_language = options.source_language.to_ascii_lowercase();
    if !crate::language_code(&source_language) || options.target_languages.is_empty() {
        return Err("a valid source language and target languages are required".into());
    }
    let mut targets = options
        .target_languages
        .iter()
        .map(|lang| lang.to_ascii_lowercase())
        .collect::<Vec<_>>();
    if targets
        .iter()
        .any(|lang| !crate::language_code(lang) || *lang == source_language)
    {
        return Err(
            "target language codes must be valid and differ from the source language".into(),
        );
    }
    targets.sort();
    targets.dedup();
    let targets = targets.iter().map(String::as_str).collect::<Vec<_>>();
    let selected_targets = |part| match selection {
        Some(selection) => selection.targets_for(&targets, part),
        None => targets.clone(),
    };
    let caption_targets = selected_targets(InterfacePart::Captions);
    let nstr_targets = selected_targets(InterfacePart::Nstr);
    let fill_from_source = options.domain == Domain::Interface
        && options.format == TranslationSourceFormat::Edt
        && !caption_targets.is_empty()
        && crate::settings::fills_empty_interface_translations(tree)?;
    let nstr_options = PreviewOptions {
        target_languages: &nstr_targets,
        ..*options
    };
    let fill_nstr_from_source = options.domain == Domain::Interface
        && !nstr_targets.is_empty()
        && crate::fills_empty_nstr_translations(tree, options.format, options.storages)?;
    let selected_files = tree.entries().iter().filter(|file: &&SourceEntry| {
        if file.kind() == SourceKind::Module {
            !nstr_targets.is_empty() && include(TranslationResourceKind::Module)
        } else {
            !caption_targets.is_empty()
        }
    });
    let resources = translation_resources(
        options.format,
        owner,
        selected_files.clone().map(SourceEntry::path),
    )
    .map_err(|err| err.to_string())?;
    let mut physical = resources
        .iter()
        .map(|(resource, path)| (path, resource))
        .collect::<BTreeMap<_, _>>();
    let mut entries = Vec::new();
    for file in selected_files {
        if options.format == TranslationSourceFormat::Edt
            && file.path().as_str().starts_with(".ibcmd-provenance/")
        {
            continue;
        }
        let Some(resource) = physical.remove(file.path()) else {
            let raw = file.path().as_str();
            let scope_path = raw.strip_prefix("src/").unwrap_or(raw);
            if let Some(detail) = unmapped_resource_detail(options.format, scope_path, file.kind())
                && in_scope(scope_path, options.scopes)
            {
                entries.push(file_diagnostic(
                    owner,
                    file.path(),
                    file.path().as_str(),
                    PreviewStatus::Unsupported,
                    detail,
                ));
            }
            continue;
        };
        let context = resource.dictionary_path.as_str();
        if !include(resource.kind) {
            continue;
        }
        let resource_in_scope = in_scope(context, options.scopes)
            || resource
                .key_prefix
                .as_deref()
                .is_some_and(|prefix| nested_metadata_in_scope(context, prefix, options.scopes));
        let contains_scoped_metadata = !resource_in_scope
            && resource.kind == TranslationResourceKind::Metadata
            && options.domain == Domain::Interface
            && ((options.format == TranslationSourceFormat::Edt
                && NESTED_METADATA_SCOPES.iter().any(|&(_, collection)| {
                    let directory = nested_metadata_directory(context, collection);
                    options
                        .scopes
                        .iter()
                        .any(|scope| in_scope(scope, &[&directory]))
                }))
                || (resource.key_prefix.is_none()
                    && options.scopes.iter().any(|scope| {
                        in_scope(scope, &[&nested_metadata_directory(context, "Commands")])
                    })));
        if !resource_in_scope && !contains_scoped_metadata {
            continue;
        }
        if resource.kind == TranslationResourceKind::Module {
            entries.extend(preview_module(
                file,
                owner,
                context,
                projects,
                &nstr_options,
                fill_nstr_from_source,
            ));
            continue;
        }
        if options.domain == Domain::Model
            && (resource.kind == TranslationResourceKind::Form || resource.key_prefix.is_some())
        {
            entries.push(file_diagnostic(
                owner,
                file.path(),
                context,
                PreviewStatus::Unsupported,
                "nested metadata and form symbols have no verified model extraction",
            ));
            continue;
        }
        match read_fields(file.bytes(), options, resource, resource_in_scope) {
            Ok((fields, unsupported_commands)) => {
                let caption = matches!(
                    resource.kind,
                    TranslationResourceKind::Metadata | TranslationResourceKind::Form
                );
                let spreadsheet = options.format == TranslationSourceFormat::Edt
                    && file.path().as_str().ends_with(".mxlx");
                let spreadsheet_targets: BTreeSet<&str> = if fill_from_source
                    && spreadsheet
                    && options.storages.contains(&Storage::Context)
                {
                    caption_targets
                        .iter()
                        .copied()
                        .filter(|target| {
                            crate::has_interface_context(projects, options.owners, target, context)
                        })
                        .collect()
                } else {
                    BTreeSet::new()
                };
                for command in unsupported_commands {
                    for &target in &caption_targets {
                        let mut diagnostic = file_diagnostic(
                            owner,
                            file.path(),
                            &command,
                            PreviewStatus::Unsupported,
                            "object command captions have no verified dictionary address",
                        );
                        diagnostic.target_language = Some(target.to_owned());
                        entries.push(diagnostic);
                    }
                }
                for (key, variants) in fields {
                    for &target in &caption_targets {
                        let mut entry = PreviewEntry {
                            location: TranslationLocation {
                                owner: (*owner).to_owned(),
                                resource: context.to_owned(),
                                key: Some(key.clone()),
                                source_path: file.path().as_str().to_owned(),
                                line: None,
                            },
                            target_language: Some(target.to_owned()),
                            source: None,
                            previous: variants.get(target).cloned(),
                            value: None,
                            status: PreviewStatus::MissingSource,
                            dictionary: Vec::new(),
                            detail: None,
                        };
                        let source = variants
                            .get(&source_language)
                            .filter(|source| !source.is_empty());
                        let request = Lookup {
                            domain: options.domain,
                            language: target,
                            owners: options.owners,
                            storages: options.storages,
                            key_case: options.key_case,
                            context: Some((context, &key)),
                            source: source.map_or("", String::as_str),
                        };
                        if let Some(source) = source {
                            entry.source = Some(source.clone());
                            apply_lookup(&mut entry, resolve(projects, &request));
                            let fallback = if spreadsheet {
                                spreadsheet_targets.contains(target)
                            } else {
                                caption
                                    || (resource.kind == TranslationResourceKind::Template
                                        && entry.previous.as_deref().is_none_or(str::is_empty))
                            };
                            if fill_from_source
                                && fallback
                                && matches!(
                                    entry.status,
                                    PreviewStatus::Missing | PreviewStatus::Empty
                                )
                            {
                                let source_translation = if caption {
                                    // EDT caption import copies the current source value
                                    // after applying the target languages from storage.
                                    Outcome::Missing
                                } else {
                                    resolve(
                                        projects,
                                        &Lookup {
                                            language: &source_language,
                                            ..request
                                        },
                                    )
                                };
                                match source_translation {
                                    Outcome::Translated(translation) => {
                                        apply_lookup(&mut entry, Outcome::Translated(translation));
                                    }
                                    Outcome::Conflict(origins) => {
                                        apply_lookup(&mut entry, Outcome::Conflict(origins));
                                    }
                                    Outcome::Empty(_) | Outcome::Missing => {
                                        entry.value = Some(source.clone());
                                        entry.status = if entry.previous.as_deref() == Some(source)
                                        {
                                            PreviewStatus::Unchanged
                                        } else {
                                            PreviewStatus::Translated
                                        };
                                    }
                                }
                            }
                        } else if entry.previous.is_some()
                            && ((fill_from_source && caption)
                                || spreadsheet_targets.contains(target))
                        {
                            // A context key does not need source text to identify the field.
                            if caption && options.storages.contains(&Storage::Context) {
                                apply_lookup(
                                    &mut entry,
                                    resolve(
                                        projects,
                                        &Lookup {
                                            storages: &[Storage::Context],
                                            ..request
                                        },
                                    ),
                                );
                            }
                            if matches!(
                                entry.status,
                                PreviewStatus::MissingSource
                                    | PreviewStatus::Missing
                                    | PreviewStatus::Empty
                            ) {
                                entry.status = PreviewStatus::Cleared;
                            }
                        }
                        entries.push(entry);
                    }
                }
            }
            Err(problem) => {
                let (status, reason) = match &problem {
                    TemplateProblem::Read(message) => (PreviewStatus::ReadError, message.as_str()),
                    TemplateProblem::Unsupported(message) => (PreviewStatus::Unsupported, *message),
                };
                entries.push(file_diagnostic(owner, file.path(), context, status, reason));
            }
        }
    }
    entries.sort_by(|a, b| {
        (
            &a.location.resource,
            &a.location.key,
            &a.target_language,
            &a.location.source_path,
            a.location.line,
        )
            .cmp(&(
                &b.location.resource,
                &b.location.key,
                &b.target_language,
                &b.location.source_path,
                b.location.line,
            ))
    });
    Ok(Inventory {
        entries,
        interface_parts: selection.map(|selection| selection.describe(&targets)),
    })
}

fn preview_module(
    file: &ibcmd_xml::source_tree::SourceEntry,
    owner: &str,
    context: &str,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
    fill_from_source: bool,
) -> Vec<PreviewEntry> {
    let diagnostic = |status, detail| file_diagnostic(owner, file.path(), context, status, detail);
    if options.domain == Domain::Model {
        return vec![diagnostic(
            PreviewStatus::Unsupported,
            "BSL model symbols have no verified extraction",
        )];
    }
    let module = match std::str::from_utf8(file.bytes()) {
        Ok(module) => module,
        Err(error) => return vec![diagnostic(PreviewStatus::ReadError, &error.to_string())],
    };
    let nstr = NstrOptions {
        resource: context,
        owners: options.owners,
        source_language: options.source_language,
        target_languages: options.target_languages,
        storages: options.storages,
        key_case: options.key_case,
        placeholder_policy: options.placeholder_policy,
        fill_from_source,
    };
    let findings = match preview_nstr(module, projects, &nstr) {
        Ok(findings) => findings,
        Err(error) => {
            let mut entry = diagnostic(PreviewStatus::ReadError, &error.message);
            entry.location.line = Some(error.line);
            return vec![entry];
        }
    };
    findings
        .into_iter()
        .map(|finding| PreviewEntry {
            location: TranslationLocation {
                owner: owner.to_owned(),
                resource: context.to_owned(),
                key: finding.key,
                source_path: file.path().as_str().to_owned(),
                line: Some(finding.line),
            },
            target_language: finding.target_language,
            source: finding.source,
            previous: finding.previous,
            value: finding.value,
            status: match finding.status {
                NstrStatus::Translated => PreviewStatus::Translated,
                NstrStatus::Unchanged => PreviewStatus::Unchanged,
                NstrStatus::Missing => PreviewStatus::Missing,
                NstrStatus::MissingSource => PreviewStatus::MissingSource,
                NstrStatus::Empty => PreviewStatus::Empty,
                NstrStatus::Unsupported => PreviewStatus::Unsupported,
                NstrStatus::Conflict => PreviewStatus::Conflict,
                NstrStatus::InvalidTranslation => PreviewStatus::InvalidTranslation,
            },
            dictionary: finding
                .origins
                .into_iter()
                .map(|origin| DictionaryLocation {
                    path: origin.path,
                    line: origin.line,
                    key: origin.key,
                })
                .collect(),
            detail: finding.description,
        })
        .collect()
}

fn apply_lookup(entry: &mut PreviewEntry, outcome: Outcome<'_>) {
    entry.status = match outcome {
        Outcome::Missing => PreviewStatus::Missing,
        Outcome::Empty(origins) => {
            entry.dictionary = origins.into_iter().map(DictionaryLocation::from).collect();
            PreviewStatus::Empty
        }
        Outcome::Translated(translation) => {
            entry.value = Some(translation.value.clone());
            entry.dictionary.push(translation.into());
            if entry.value == entry.previous {
                PreviewStatus::Unchanged
            } else {
                PreviewStatus::Translated
            }
        }
        Outcome::Conflict(origins) => {
            entry.dictionary = origins.into_iter().map(DictionaryLocation::from).collect();
            PreviewStatus::Conflict
        }
    };
}

fn in_scope(context: &str, scopes: &[&str]) -> bool {
    scopes.is_empty()
        || scopes.iter().any(|scope| {
            context == *scope
                || context
                    .strip_prefix(scope)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
}

fn unmapped_resource_detail(
    format: TranslationSourceFormat,
    path: &str,
    kind: SourceKind,
) -> Option<&'static str> {
    let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
    let help = match format {
        TranslationSourceFormat::Edt => {
            let has_help_owner = |owner: &str| owner == "Configuration" || owner.contains('/');
            name == "Help.help"
                || (name.ends_with(".html") || name.ends_with(".xhtml"))
                    && directory.strip_suffix("/Help").is_some_and(has_help_owner)
                || path
                    .split_once("/Help/_files/")
                    .is_some_and(|(owner, _)| has_help_owner(owner))
        }
        TranslationSourceFormat::DesignerXml => {
            (name == "Help.xml" && (directory == "Ext" || directory.ends_with("/Ext")))
                || path.starts_with("Ext/Help/")
                || path.contains("/Ext/Help/")
        }
    };
    if help {
        return Some("help content has no dictionary address");
    }
    let template_directory = path.starts_with("CommonTemplates/") || path.contains("/Templates/");
    if kind == SourceKind::Template || template_directory && name.starts_with("Template.") {
        return Some("template content has no dictionary address");
    }
    matches!(kind, SourceKind::Module | SourceKind::Form)
        .then_some("resource layout has no dictionary address")
}

fn nested_metadata_directory(context: &str, collection: &str) -> String {
    let owner = context.rsplit_once('/').map_or(context, |(owner, _)| owner);
    format!("{owner}/{collection}")
}

fn nested_metadata_in_scope(context: &str, prefix: &str, scopes: &[&str]) -> bool {
    NESTED_METADATA_SCOPES
        .iter()
        .any(|&(key_prefix, collection)| {
            prefix.strip_prefix(key_prefix).is_some_and(|name| {
                in_scope(
                    &format!("{}/{name}", nested_metadata_directory(context, collection)),
                    scopes,
                )
            })
        })
}

fn file_diagnostic(
    owner: &str,
    path: &SourcePath,
    resource: &str,
    status: PreviewStatus,
    detail: &str,
) -> PreviewEntry {
    PreviewEntry {
        location: TranslationLocation {
            owner: owner.to_owned(),
            resource: resource.to_owned(),
            key: None,
            source_path: path.as_str().to_owned(),
            line: None,
        },
        target_language: None,
        source: None,
        previous: None,
        value: None,
        status,
        dictionary: Vec::new(),
        detail: Some(detail.to_owned()),
    }
}

type Fields = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Clone, Default)]
pub(crate) struct NamespaceScope<'a>(Rc<BTreeMap<&'a str, &'a str>>);

impl<'a> NamespaceScope<'a> {
    pub(crate) fn with_element(&self, element: &'a XmlElement) -> Self {
        let mut scope = self.clone();
        for attribute in element.attributes() {
            if let AttributeKind::Namespace(prefix) = attribute.kind() {
                Rc::make_mut(&mut scope.0)
                    .insert(prefix.as_deref().unwrap_or_default(), attribute.value());
            }
        }
        scope
    }

    pub(crate) fn matches(&self, element: &XmlElement, expected: Option<&str>) -> bool {
        let prefix = element.name().prefix();
        let uri = element
            .attributes()
            .iter()
            .rev()
            .find_map(|attribute| match attribute.kind() {
                AttributeKind::Namespace(declared) if declared.as_deref() == prefix => {
                    Some(attribute.value())
                }
                _ => None,
            })
            .or_else(|| self.0.get(prefix.unwrap_or_default()).copied())
            .filter(|uri| !uri.is_empty());
        uri == expected && (expected.is_some() || prefix.is_none())
    }

    pub(crate) fn has_type(&self, element: &XmlElement, namespace: &str, local: &str) -> bool {
        element.attributes().iter().any(|attribute| {
            let AttributeKind::Ordinary(name) = attribute.kind() else {
                return false;
            };
            if name.local() != "type"
                || name.prefix().and_then(|p| self.0.get(p).copied())
                    != Some("http://www.w3.org/2001/XMLSchema-instance")
            {
                return false;
            }
            let (prefix, name) = attribute
                .value()
                .split_once(':')
                .unwrap_or(("", attribute.value()));
            name == local && self.0.get(prefix).copied() == Some(namespace)
        })
    }
}

fn read_fields(
    bytes: &[u8],
    options: &PreviewOptions<'_>,
    resource: &TranslationResource,
    resource_in_scope: bool,
) -> Result<(Fields, Vec<String>), TemplateProblem> {
    let document = XmlReader::from_slice(bytes).map_err(|err| err.to_string())?;
    let root = document.root();
    let mut fields = Fields::new();
    let mut unsupported_commands = Vec::new();
    match (resource.kind, options.domain) {
        (TranslationResourceKind::Metadata, Domain::Interface) => {
            let properties = metadata_properties(root, options.format)?;
            let root_scope = NamespaceScope::default().with_element(root);
            let scope = match options.format {
                TranslationSourceFormat::Edt => root_scope,
                TranslationSourceFormat::DesignerXml => root_scope
                    .with_element(designer_metadata_object(root)?)
                    .with_element(properties),
            };
            if resource_in_scope {
                add_fields(
                    &mut fields,
                    options.format,
                    properties,
                    resource.key_prefix.as_deref(),
                    &scope,
                )?;
            }
            if options.format == TranslationSourceFormat::Edt {
                for member in children(properties) {
                    if let Some(prefix) = nested_edt_metadata_prefix(member)?
                        && (resource_in_scope
                            || nested_metadata_in_scope(
                                resource.dictionary_path.as_str(),
                                &prefix,
                                options.scopes,
                            ))
                    {
                        add_fields(
                            &mut fields,
                            options.format,
                            member,
                            Some(&prefix),
                            &scope.with_element(member),
                        )?;
                    }
                }
            }
            if resource.key_prefix.is_none() {
                unsupported_commands = unsupported_object_command_contexts(
                    root,
                    options.format,
                    resource.dictionary_path.as_str(),
                    options.scopes,
                    resource_in_scope,
                )?;
            }
        }
        (TranslationResourceKind::Metadata, Domain::Model) => {
            let properties = metadata_properties(root, options.format)?;
            if let Some(name) =
                children(properties).find(|item| item.name().local().eq_ignore_ascii_case("name"))
            {
                fields.insert(
                    "Name".into(),
                    BTreeMap::from([(
                        options.source_language.to_ascii_lowercase(),
                        leaf_text(name)?,
                    )]),
                );
            }
        }
        (TranslationResourceKind::Form, Domain::Interface) => {
            if root.name().local() != "Form" {
                return Err("expected a Form document".to_owned().into());
            }
            let root_scope = NamespaceScope::default().with_element(root);
            add_fields(&mut fields, options.format, root, None, &root_scope)?;
            if options.format == TranslationSourceFormat::Edt {
                for property in edt_form_nested_properties(root)? {
                    let mut slots = BTreeMap::new();
                    for field in children(property.parent).filter(|node| {
                        node.name().local() == property.tag && property.scope.matches(node, None)
                    }) {
                        save_pair(
                            &mut slots,
                            field,
                            options.format,
                            &property.scope.with_element(field),
                            &property.key,
                        )?;
                    }
                    if !slots.is_empty() && fields.insert(property.key.clone(), slots).is_some() {
                        return Err(format!(
                            "multiple localized form members for {}",
                            property.key
                        )
                        .into());
                    }
                }
            }
            let mut pending = vec![(root, root_scope)];
            while let Some((parent, scope)) = pending.pop() {
                for child in children(parent) {
                    let child_scope = scope.with_element(child);
                    if let Some(prefix) = form_member(options.format, parent, child)? {
                        add_fields(
                            &mut fields,
                            options.format,
                            child,
                            Some(&prefix),
                            &child_scope,
                        )?;
                    }
                    pending.push((child, child_scope));
                }
            }
        }
        (TranslationResourceKind::Template, Domain::Interface) => {
            for (key, property) in template::fields(root)?.fields {
                let mut variants = BTreeMap::new();
                read_wrapped_variants(&mut variants, property.element, &property.scope, &key)?;
                if variants.is_empty() {
                    continue;
                }
                if let Some(previous) = fields.get(&key) {
                    if previous != &variants
                        || !(key.starts_with("DataSet.") || key.starts_with("Formats."))
                    {
                        return Err(
                            format!("multiple localized template properties for {key}").into()
                        );
                    }
                } else {
                    fields.insert(key, variants);
                }
            }
        }
        (TranslationResourceKind::Template, Domain::Model) => {
            return Err(TemplateProblem::Unsupported(
                "template model symbols have no verified extraction",
            ));
        }
        _ => (),
    }
    Ok((fields, unsupported_commands))
}

/// Object-command descriptors reside in the owner's metadata in both formats.
/// Unlike form commands and CommandModule, their caption dictionary address is
/// not measured. Report the physical owner and logical member without guessing
/// a translation key or treating empty localized wrappers as actual strings.
fn unsupported_object_command_contexts(
    root: &XmlElement,
    format: TranslationSourceFormat,
    context: &str,
    scopes: &[&str],
    resource_in_scope: bool,
) -> Result<Vec<String>, String> {
    let (container, tag, name_tag) = match format {
        TranslationSourceFormat::Edt => (root, "commands", "name"),
        TranslationSourceFormat::DesignerXml => {
            let Some(objects) = child(designer_metadata_object(root)?, "ChildObjects") else {
                return Ok(Vec::new());
            };
            (objects, "Command", "Name")
        }
    };
    let directory = nested_metadata_directory(context, "Commands");
    let mut result = Vec::new();
    for command in children(container).filter(|node| node.name().local() == tag) {
        let properties = match format {
            TranslationSourceFormat::Edt => command,
            TranslationSourceFormat::DesignerXml => {
                let Some(properties) = child(command, "Properties") else {
                    continue;
                };
                properties
            }
        };
        if !children(properties).any(|field| {
            matches!(
                canonical_field(field.name().local()),
                Some("Synonym" | "ToolTip")
            ) && children(field).next().is_some()
        }) {
            continue;
        }
        let name = child(properties, name_tag)
            .map(leaf_text)
            .transpose()?
            .filter(|name| !name.is_empty())
            .ok_or("localized object command has no name")?;
        let command_context = format!("{directory}/{name}");
        if resource_in_scope || in_scope(&command_context, scopes) {
            result.push(command_context);
        }
    }
    Ok(result)
}

pub(crate) fn nested_edt_metadata_prefix(element: &XmlElement) -> Result<Option<String>, String> {
    let prefix: fn(&str) -> String = match element.name().local() {
        "forms" => nested_form_key_prefix,
        "templates" => nested_template_key_prefix,
        _ => return Ok(None),
    };
    if !children(element).any(|field| canonical_field(field.name().local()).is_some()) {
        return Ok(None);
    }
    let name = child(element, "name")
        .map(leaf_text)
        .transpose()?
        .filter(|name| !name.is_empty())
        .ok_or("localized nested descriptor has no name")?;
    Ok(Some(prefix(&name)))
}

pub(crate) fn metadata_properties(
    root: &XmlElement,
    format: TranslationSourceFormat,
) -> Result<&XmlElement, String> {
    match format {
        TranslationSourceFormat::Edt => Ok(root),
        TranslationSourceFormat::DesignerXml => {
            child(designer_metadata_object(root)?, "Properties")
                .ok_or_else(|| "missing descriptor Properties".into())
        }
    }
}

fn designer_metadata_object(root: &XmlElement) -> Result<&XmlElement, String> {
    if root.name().local() != "MetaDataObject" {
        return Err("expected a MetaDataObject descriptor".into());
    }
    children(root)
        .next()
        .ok_or_else(|| "missing descriptor Properties".into())
}

pub(crate) fn form_member(
    format: TranslationSourceFormat,
    parent: &XmlElement,
    element: &XmlElement,
) -> Result<Option<String>, String> {
    let class = match format {
        TranslationSourceFormat::Edt => match element.name().local() {
            "items" => "Item",
            "attributes" => "Attribute",
            "commands" => "Command",
            "formCommands" if parent.name().local() == "Form" => "Command",
            _ => return Ok(None),
        },
        TranslationSourceFormat::DesignerXml => {
            match (parent.name().local(), element.name().local()) {
                ("ChildItems", _) => "Item",
                ("Attributes", "Attribute") => "Attribute",
                ("Commands", "Command") => "Command",
                _ => return Ok(None),
            }
        }
    };
    if !children(element).any(|field| canonical_field(field.name().local()).is_some()) {
        return Ok(None);
    }
    let name = match format {
        TranslationSourceFormat::Edt => child(element, "name").map(leaf_text).transpose()?,
        TranslationSourceFormat::DesignerXml => element.attributes().iter().find_map(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if name.local() == "name")
                .then(|| attr.value().to_owned())
        }),
    };
    let name = name
        .filter(|name| !name.is_empty())
        .ok_or("localized form member has no name")?;
    Ok(Some(format!("{class}.{name}")))
}

pub(crate) fn canonical_field(name: &str) -> Option<&'static str> {
    match name {
        "synonym" | "Synonym" => Some("Synonym"),
        "title" | "Title" => Some("Title"),
        "toolTip" | "ToolTip" => Some("ToolTip"),
        "extendedPresentation" | "ExtendedPresentation" => Some("ExtendedPresentation"),
        "explanation" | "Explanation" => Some("Explanation"),
        _ => None,
    }
}

pub(crate) struct EdtFormProperty<'a> {
    pub key: String,
    pub parent: &'a XmlElement,
    pub tag: &'static str,
    pub scope: NamespaceScope<'a>,
}

pub(crate) fn edt_form_nested_properties(
    root: &XmlElement,
) -> Result<Vec<EdtFormProperty<'_>>, String> {
    const FORM_NS: &str = "http://g5.1c.ru/v8/dt/form";
    let scope = NamespaceScope::default().with_element(root);
    if !scope.matches(root, Some(FORM_NS)) || root.name().local() != "Form" {
        return Ok(Vec::new());
    }
    let mut properties = Vec::new();
    for attribute in unqualified_children(root, &scope, "attributes") {
        let attribute_scope = scope.with_element(attribute);
        for column in unqualified_children(attribute, &attribute_scope, "columns") {
            let column_scope = attribute_scope.with_element(column);
            if unqualified_children(column, &column_scope, "title")
                .next()
                .is_none()
            {
                continue;
            }
            let attribute_name = edt_form_node_name(attribute, &attribute_scope)?;
            let column_name = edt_form_node_name(column, &column_scope)?;
            properties.push(EdtFormProperty {
                key: format!("Attribute.{attribute_name}.{column_name}.Title"),
                parent: column,
                tag: "title",
                scope: column_scope,
            });
        }
    }
    let mut pending = vec![(root, scope)];
    while let Some((parent, scope)) = pending.pop() {
        for item in unqualified_children(parent, &scope, "items") {
            let item_scope = scope.with_element(item);
            if item_scope.has_type(item, FORM_NS, "FormField") {
                for extension in unqualified_children(item, &item_scope, "extInfo") {
                    let extension_scope = item_scope.with_element(extension);
                    for (index, choice) in
                        unqualified_children(extension, &extension_scope, "choiceList").enumerate()
                    {
                        let choice_scope = extension_scope.with_element(choice);
                        if unqualified_children(choice, &choice_scope, "presentation")
                            .next()
                            .is_some()
                        {
                            let name = edt_form_node_name(item, &item_scope)?;
                            properties.push(EdtFormProperty {
                                key: format!("Item.{name}.ChoiceList.{index}.Presentation"),
                                parent: choice,
                                tag: "presentation",
                                scope: choice_scope,
                            });
                        }
                    }
                    if unqualified_children(extension, &extension_scope, "editFormat")
                        .next()
                        .is_some()
                    {
                        let name = edt_form_node_name(item, &item_scope)?;
                        properties.push(EdtFormProperty {
                            key: format!("Item.{name}.EditFormat"),
                            parent: extension,
                            tag: "editFormat",
                            scope: extension_scope,
                        });
                    }
                }
            }
            pending.push((item, item_scope));
        }
    }
    Ok(properties)
}

fn unqualified_children<'a, 'scope>(
    parent: &'a XmlElement,
    scope: &'scope NamespaceScope<'a>,
    tag: &'static str,
) -> impl Iterator<Item = &'a XmlElement> + use<'a, 'scope> {
    children(parent).filter(move |node| node.name().local() == tag && scope.matches(node, None))
}

fn edt_form_node_name<'a>(
    node: &'a XmlElement,
    scope: &NamespaceScope<'a>,
) -> Result<String, String> {
    unqualified_children(node, scope, "name")
        .next()
        .map(leaf_text)
        .transpose()?
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "localized EDT form member has no name".into())
}

pub(crate) fn field_key(name: &str, prefix: Option<&str>) -> String {
    prefix.map_or_else(|| name.to_owned(), |prefix| format!("{prefix}.{name}"))
}

fn add_fields(
    fields: &mut Fields,
    format: TranslationSourceFormat,
    element: &XmlElement,
    prefix: Option<&str>,
    scope: &NamespaceScope<'_>,
) -> Result<(), String> {
    let mut localized: Fields = BTreeMap::new();
    for field in children(element) {
        let Some(name) = canonical_field(field.name().local()) else {
            continue;
        };
        let key = field_key(name, prefix);
        let existing = localized.contains_key(&key);
        let slots = localized.entry(key.clone()).or_default();
        let field_scope = scope.with_element(field);
        match format {
            TranslationSourceFormat::Edt => save_pair(slots, field, format, &field_scope, &key)?,
            TranslationSourceFormat::DesignerXml => {
                if existing {
                    return Err(format!("multiple localized properties for {key}"));
                }
                read_wrapped_variants(slots, field, &field_scope, &key)?;
            }
        }
    }
    for (key, slots) in localized {
        if !slots.is_empty() && fields.insert(key.clone(), slots).is_some() {
            return Err(format!("multiple localized form members for {key}"));
        }
    }
    Ok(())
}

fn read_wrapped_variants(
    slots: &mut BTreeMap<String, String>,
    field: &XmlElement,
    scope: &NamespaceScope<'_>,
    key: &str,
) -> Result<(), String> {
    for item in children(field) {
        if item.name().local() != "item" || !scope.matches(item, Some(DESIGNER_DATA_CORE)) {
            return Err(format!("unexpected localized item in {key}"));
        }
        save_pair(
            slots,
            item,
            TranslationSourceFormat::DesignerXml,
            &scope.with_element(item),
            key,
        )?;
    }
    Ok(())
}

fn save_pair(
    slots: &mut BTreeMap<String, String>,
    container: &XmlElement,
    format: TranslationSourceFormat,
    scope: &NamespaceScope<'_>,
    key: &str,
) -> Result<(), String> {
    let (lang_tag, text_tag, namespace) = match format {
        TranslationSourceFormat::Edt => ("key", "value", None),
        TranslationSourceFormat::DesignerXml => ("lang", "content", Some(DESIGNER_DATA_CORE)),
    };
    let mut elements = children(container).peekable();
    if format == TranslationSourceFormat::Edt && elements.peek().is_none() {
        return Ok(());
    }
    let (mut lang, mut text) = (None, None);
    for element in elements {
        let tag = element.name().local();
        let selected = match tag {
            tag if tag == lang_tag => &mut lang,
            tag if tag == text_tag => &mut text,
            _ => continue,
        };
        if !scope.matches(element, namespace) {
            return Err(format!("unexpected namespace for localized {tag} in {key}"));
        }
        if selected.replace(element).is_some() {
            return Err(format!("multiple localized {tag} elements in {key}"));
        }
    }
    let (Some(lang), Some(text)) = (lang, text) else {
        return Err(format!("incomplete localized value for {key}"));
    };
    let lang = leaf_text(lang)?;
    let language = lang.trim();
    if language.is_empty() {
        return Err(format!("incomplete localized value for {key}"));
    }
    if slots
        .insert(language.to_ascii_lowercase(), leaf_text(text)?)
        .is_some()
    {
        return Err(format!("multiple localized values for {key} in {language}"));
    }
    Ok(())
}

pub(crate) fn children(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(element) => Some(element),
        _ => None,
    })
}

pub(crate) fn child<'a>(element: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    children(element).find(|candidate| candidate.name().local() == name)
}

pub(crate) fn leaf_text(element: &XmlElement) -> Result<String, String> {
    let mut text = String::new();
    for node in element.children() {
        match node {
            XmlNode::Text(value) => text.push_str(value.value()),
            XmlNode::CData(value) => text.push_str(value.value()),
            XmlNode::Element(_) => {
                return Err(format!("expected plain text in {}", element.name().local()));
            }
            _ => (),
        }
    }
    Ok(text)
}
