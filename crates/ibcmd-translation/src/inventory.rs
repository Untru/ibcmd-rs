use crate::format_string::english_format_keys;
use crate::template::{self, TemplateProblem};
use crate::{
    DictionaryProject, Domain, InterfacePart, InterfaceSelection, KeyCase, Lookup, NstrOptions,
    NstrPlaceholderPolicy, NstrStatus, Outcome, Storage, TranslationEntry, preview_nstr, resolve,
};
use ibcmd_edt::{
    TranslationResource, TranslationResourceKind, TranslationSourceFormat, translation_resources,
};
use ibcmd_xml::source_tree::{SourceEntry, SourceKind, SourcePath, SourceTree};
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

pub(crate) const DESIGNER_DATA_CORE: &str = "http://v8.1c.ru/8.1/data/core";

const NESTED_METADATA_SCOPES: &[(&str, &str)] = &[
    ("AddressingAttribute", "AddressingAttributes"),
    ("Attribute", "Attributes"),
    ("Column", "Columns"),
    ("Command", "Commands"),
    ("Dimension", "Dimensions"),
    ("EnumValue", "EnumValues"),
    ("Form", "Forms"),
    ("Language", "Languages"),
    ("Method", "Methods"),
    ("Operation", "Operations"),
    ("Parameter", "Parameters"),
    ("Resource", "Resources"),
    ("StandardAttribute", "StandardAttributes"),
    ("TabularSection", "TabularSections"),
    ("Template", "Templates"),
    ("URLTemplate", "URLTemplates"),
];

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
    /// Fill missing or empty interface translations from the source language even when
    /// project preferences do not enable `fillEmptyInterfaceTranslationFromSource`.
    pub fill_empty_from_source: bool,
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

pub(crate) type SourceFallbacks = BTreeSet<(String, String, String)>;

pub(crate) fn preview_selected(
    tree: &SourceTree,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
    selection: Option<&InterfaceSelection>,
    include: impl Fn(TranslationResourceKind) -> bool,
) -> Result<Inventory, String> {
    preview_selected_with_fallbacks(tree, projects, options, selection, include)
        .map(|(inventory, ..)| inventory)
}

pub(crate) fn preview_selected_with_fallbacks(
    tree: &SourceTree,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
    selection: Option<&InterfaceSelection>,
    include: impl Fn(TranslationResourceKind) -> bool,
) -> Result<(Inventory, SourceFallbacks, Vec<SourcePath>), String> {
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
        && !caption_targets.is_empty()
        && (options.fill_empty_from_source
            || (options.format == TranslationSourceFormat::Edt
                && crate::settings::fills_empty_interface_translations(tree)?));
    let english_formats = options.domain == Domain::Interface
        && options.format == TranslationSourceFormat::Edt
        && !caption_targets.is_empty()
        && edt_uses_english_script(tree)?;
    let nstr_options = PreviewOptions {
        target_languages: &nstr_targets,
        ..*options
    };
    let fill_nstr_from_source = options.domain == Domain::Interface
        && !nstr_targets.is_empty()
        && (options.fill_empty_from_source
            || crate::fills_empty_nstr_translations(tree, options.format, options.storages)?);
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
    let mut source_fallbacks = SourceFallbacks::new();
    let mut spreadsheets = Vec::new();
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
                || (options.format == TranslationSourceFormat::DesignerXml
                    && resource.key_prefix.is_none()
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
            Ok(ResourceFields {
                fields,
                expressions,
                format_keys,
                unsupported_commands,
            }) => {
                let caption = matches!(
                    resource.kind,
                    TranslationResourceKind::Metadata
                        | TranslationResourceKind::Form
                        | TranslationResourceKind::Flowchart
                ) || is_form_appearance(resource);
                let spreadsheet = options.format == TranslationSourceFormat::Edt
                    && file.path().as_str().ends_with(".mxlx");
                let fill_from_context =
                    fill_from_source && options.storages.contains(&Storage::Context);
                let rebuild_localized = options.format == TranslationSourceFormat::Edt
                    && fill_from_context
                    && (caption || spreadsheet);
                // MoxelLoadingPostprocessor registers languages on the document,
                // even when all its cells are parameters with no local strings.
                if spreadsheet && rebuild_localized {
                    spreadsheets.push(file.path().clone());
                }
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
                for ((key, variants), is_expression) in fields
                    .into_iter()
                    .map(|entry| (entry, false))
                    .chain(expressions.into_iter().map(|entry| (entry, true)))
                {
                    if variants.is_empty() && !rebuild_localized {
                        continue;
                    }
                    let allow_missing_slot = (spreadsheet && key.starts_with("Formats."))
                        || (key.starts_with("Language.") && key.ends_with(".Synonym"));
                    let normalize_format = english_formats && format_keys.contains(&key);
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
                            apply_lookup(&mut entry, resolve(projects, &request), normalize_format);
                            let fallback = if spreadsheet {
                                rebuild_localized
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
                                let source_translation = if caption || spreadsheet {
                                    // These EDT importers fill from the inline source
                                    // after applying the selected target languages.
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
                                        apply_lookup(
                                            &mut entry,
                                            Outcome::Translated(translation),
                                            false,
                                        );
                                        // A source dictionary also fills only missing NStr variants.
                                        if is_expression {
                                            source_fallbacks.insert((
                                                file.path().as_str().to_owned(),
                                                key.clone(),
                                                target.to_owned(),
                                            ));
                                        }
                                    }
                                    Outcome::Conflict(origins) => {
                                        apply_lookup(&mut entry, Outcome::Conflict(origins), false);
                                    }
                                    Outcome::Empty(_) | Outcome::Missing => {
                                        entry.value = Some(source.clone());
                                        entry.status = if entry.previous.as_deref() == Some(source)
                                        {
                                            PreviewStatus::Unchanged
                                        } else {
                                            source_fallbacks.insert((
                                                file.path().as_str().to_owned(),
                                                key.clone(),
                                                target.to_owned(),
                                            ));
                                            PreviewStatus::Translated
                                        };
                                    }
                                }
                            }
                        } else if rebuild_localized
                            && (entry.previous.is_some() || allow_missing_slot)
                        {
                            // A context key does not need source text to identify the field.
                            apply_lookup(
                                &mut entry,
                                resolve(
                                    projects,
                                    &Lookup {
                                        storages: &[Storage::Context],
                                        ..request
                                    },
                                ),
                                normalize_format,
                            );
                            if matches!(entry.status, PreviewStatus::Missing | PreviewStatus::Empty)
                            {
                                if entry.previous.is_none() {
                                    continue;
                                }
                                entry.status = PreviewStatus::Cleared;
                            }
                        }
                        if is_expression
                            && let (Some(source), Some(value), Some(origin)) = (
                                entry.source.as_deref(),
                                entry.value.as_deref(),
                                entry.dictionary.first(),
                            )
                            && let Some((reason, blocking)) = crate::bsl::placeholder_issue(
                                &crate::bsl::placeholders(source),
                                value,
                                options.placeholder_policy,
                            )
                        {
                            entry.detail = Some(format!(
                                "{reason} {target} translation from {}:{}",
                                origin.path.display(),
                                origin.line
                            ));
                            if blocking {
                                entry.status = PreviewStatus::InvalidTranslation;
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
    Ok((
        Inventory {
            entries,
            interface_parts: selection.map(|selection| selection.describe(&targets)),
        },
        source_fallbacks,
        spreadsheets,
    ))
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

fn apply_lookup(entry: &mut PreviewEntry, outcome: Outcome<'_>, normalize_format: bool) {
    entry.status = match outcome {
        Outcome::Missing => PreviewStatus::Missing,
        Outcome::Empty(origins) => {
            entry.dictionary = origins.into_iter().map(DictionaryLocation::from).collect();
            PreviewStatus::Empty
        }
        Outcome::Translated(translation) => {
            entry.value = Some(if normalize_format {
                english_format_keys(&translation.value).into_owned()
            } else {
                translation.value.clone()
            });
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
    let mut path = context
        .rsplit_once('/')
        .map_or(context, |(owner, _)| owner)
        .to_owned();
    let mut parts = prefix.split('.');
    while let Some(class) = parts.next() {
        let Some(name) = parts.next() else {
            return false;
        };
        let Some((_, collection)) = NESTED_METADATA_SCOPES
            .iter()
            .find(|&&(member, _)| member == class)
        else {
            return false;
        };
        path.push('/');
        path.push_str(collection);
        path.push('/');
        path.push_str(name);
    }
    in_scope(&path, scopes)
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

struct ResourceFields {
    fields: Fields,
    expressions: Vec<(String, BTreeMap<String, String>)>,
    format_keys: BTreeSet<String>,
    unsupported_commands: Vec<String>,
}

fn edt_uses_english_script(tree: &SourceTree) -> Result<bool, String> {
    let path = "src/Configuration/Configuration.mdo";
    let Ok(index) = tree
        .entries()
        .binary_search_by(|entry| entry.path().as_str().cmp(path))
    else {
        return Ok(true);
    };
    let document = XmlReader::from_slice(tree.entries()[index].bytes())
        .map_err(|error| format!("{path}: {error}"))?;
    let root = document.root();
    let scope = NamespaceScope::default().with_element(root);
    let variant = unqualified_children(root, &scope, "scriptVariant")
        .next()
        .map(leaf_text)
        .transpose()?;
    // The EDT Configuration metadata defaults scriptVariant to English.
    Ok(variant
        .as_deref()
        .is_none_or(|variant| variant.trim() == "English"))
}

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

    pub(crate) fn prefix_for(&self, namespace: &str) -> Option<&str> {
        self.0
            .iter()
            .find_map(|(&prefix, &uri)| (uri == namespace && !prefix.is_empty()).then_some(prefix))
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
) -> Result<ResourceFields, TemplateProblem> {
    let document = XmlReader::from_slice(bytes).map_err(|err| err.to_string())?;
    let root = document.root();
    let mut fields = Fields::new();
    let mut expressions = Vec::new();
    let mut format_keys = BTreeSet::new();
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
                    |field| match options.format {
                        TranslationSourceFormat::Edt => edt_metadata_field(field, &scope),
                        TranslationSourceFormat::DesignerXml => {
                            canonical_field(field.name().local())
                        }
                    },
                )?;
            }
            if options.format == TranslationSourceFormat::Edt {
                for member in edt_metadata_members(properties)? {
                    if resource_in_scope
                        || nested_metadata_in_scope(
                            resource.dictionary_path.as_str(),
                            &member.prefix,
                            options.scopes,
                        )
                    {
                        add_fields(
                            &mut fields,
                            options.format,
                            member.element,
                            Some(&member.prefix),
                            &member.scope,
                            |field| edt_metadata_field(field, &member.scope),
                        )?;
                        // TLX can omit the synonym map. An adopted language without
                        // a local synonym keeps that property in the base configuration.
                        if member.element.name().local() == "languages"
                            && !children(member.element).any(|node| {
                                node.name().local() == "objectBelonging"
                                    && leaf_text(node).as_deref() == Ok("Adopted")
                            })
                        {
                            fields
                                .entry(format!("{}.Synonym", member.prefix))
                                .or_default();
                        }
                    }
                }
                format_keys.extend(
                    fields
                        .keys()
                        .filter(|key| key.ends_with(".Format") || key.ends_with(".EditFormat"))
                        .cloned(),
                );
            } else if resource.key_prefix.is_none() {
                unsupported_commands = unsupported_designer_commands(
                    root,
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
            add_fields(
                &mut fields,
                options.format,
                root,
                None,
                &root_scope,
                |field| canonical_field(field.name().local()),
            )?;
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
                    if slots.is_empty() {
                        continue;
                    }
                    if matches!(property.tag, "format" | "editFormat") {
                        format_keys.insert(property.key.clone());
                    }
                    // Language Tool keys list titles by attribute and field name, not position.
                    if property.tag == "content"
                        && property.key.split('.').nth(2) == Some("Field")
                        && fields.get(&property.key) == Some(&slots)
                    {
                        continue;
                    }
                    if fields.insert(property.key.clone(), slots).is_some() {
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
                    // Designer XML extension forms embed the inherited base-form
                    // snapshot under `<Form><BaseForm ...>`; skip it so its
                    // frozen members do not collide with the live form's members.
                    if options.format == TranslationSourceFormat::DesignerXml
                        && std::ptr::eq(parent, root)
                        && child.name().local() == "BaseForm"
                    {
                        continue;
                    }
                    let child_scope = scope.with_element(child);
                    if let Some(prefix) = form_member(options.format, parent, child)? {
                        add_fields(
                            &mut fields,
                            options.format,
                            child,
                            Some(&prefix),
                            &child_scope,
                            |field| canonical_field(field.name().local()),
                        )?;
                    }
                    pending.push((child, child_scope));
                }
            }
        }
        (
            TranslationResourceKind::Template | TranslationResourceKind::Flowchart,
            Domain::Interface,
        ) => {
            for (key, property) in xml_template_fields(root, resource)?.fields {
                if matches!(
                    property.element.name().local(),
                    "expression" | "presentationExpression"
                ) {
                    for literal in crate::bsl::expression_literals(
                        &leaf_text(property.element)?,
                        &key,
                        options.source_language,
                    ) {
                        // Repeated NStr calls may have different inline translations.
                        expressions.push((literal.key, literal.variants));
                    }
                    continue;
                }
                let mut variants = BTreeMap::new();
                read_wrapped_variants(&mut variants, property.element, &property.scope, &key)?;
                if variants.is_empty() && !key.starts_with("Formats.") {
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
                    if property.is_format
                        || is_form_appearance(resource)
                            && property.element.name().local() == "value"
                    {
                        format_keys.insert(key.clone());
                    }
                    fields.insert(key, variants);
                }
            }
        }
        (TranslationResourceKind::Flowchart, Domain::Model) => {
            return Err(TemplateProblem::Unsupported(
                "flowchart model symbols have no verified extraction",
            ));
        }
        (TranslationResourceKind::Template, Domain::Model) => {
            return Err(TemplateProblem::Unsupported(
                "template model symbols have no verified extraction",
            ));
        }
        _ => (),
    }
    Ok(ResourceFields {
        fields,
        expressions,
        format_keys,
        unsupported_commands,
    })
}

fn is_form_appearance(resource: &TranslationResource) -> bool {
    resource.kind == TranslationResourceKind::Template
        && resource
            .dictionary_path
            .as_str()
            .ends_with("/ConditionalAppearance")
}

pub(crate) fn xml_template_fields<'a>(
    root: &'a XmlElement,
    resource: &TranslationResource,
) -> Result<template::TemplateFields<'a>, TemplateProblem> {
    if resource.kind == TranslationResourceKind::Flowchart {
        return flowchart_fields(root);
    }
    if !is_form_appearance(resource) {
        return template::fields(root);
    }
    const SETTINGS_NS: &str = "http://v8.1c.ru/8.1/data-composition-system/settings";
    const CORE_NS: &str = "http://v8.1c.ru/8.1/data-composition-system/core";
    let scope = NamespaceScope::default().with_element(root);
    if root.name().local() != "ConditionalAppearance" || !scope.matches(root, Some(SETTINGS_NS)) {
        return Err(TemplateProblem::Unsupported(
            "expected a conditional appearance XML document",
        ));
    }
    let root = template::TemplateElement {
        element: root,
        scope,
        is_format: false,
    };
    let mut fields = Vec::new();
    for (item_index, item) in root
        .children(SETTINGS_NS)
        .filter(|item| item.element.name().local() == "item")
        .enumerate()
    {
        if let Some(presentation) = item.child(SETTINGS_NS, "presentation")
            && presentation.scope.has_type(
                presentation.element,
                DESIGNER_DATA_CORE,
                "LocalStringType",
            )
        {
            fields.push((
                format!("Items.{item_index}.Presentation.Content"),
                presentation,
            ));
        }
        let Some(appearance) = item.child(SETTINGS_NS, "appearance") else {
            continue;
        };
        for (value_index, parameter) in appearance
            .children(CORE_NS)
            .filter(|item| item.element.name().local() == "item")
            .enumerate()
        {
            if !parameter
                .scope
                .has_type(parameter.element, SETTINGS_NS, "SettingsParameterValue")
            {
                continue;
            }
            let Some(value) = parameter.child(CORE_NS, "value") else {
                continue;
            };
            if value
                .scope
                .has_type(value.element, DESIGNER_DATA_CORE, "LocalStringType")
            {
                fields.push((
                    format!("Items.{item_index}.Appearance.Items.{value_index}.Content"),
                    value,
                ));
            }
        }
    }
    Ok(template::TemplateFields {
        spreadsheet: None,
        fields,
    })
}

// Both EDT .scheme and Designer Flowchart.xml store captions as v8:item lists.
// SchemeFeatureKeyComputer uses the item's id only when its name is empty.
fn flowchart_fields(root: &XmlElement) -> Result<template::TemplateFields<'_>, TemplateProblem> {
    const NS: &str = "http://v8.1c.ru/8.3/xcf/scheme";
    let scope = NamespaceScope::default().with_element(root);
    if root.name().local() != "GraphicalSchema" || !scope.matches(root, Some(NS)) {
        return Err(TemplateProblem::Unsupported(
            "expected a business process flowchart",
        ));
    }
    let root = template::TemplateElement {
        element: root,
        scope,
        is_format: false,
    };
    let mut fields = Vec::new();
    if let Some(items) = root.child(NS, "Items") {
        for item in items.children(NS) {
            let Some(properties) = item.child(NS, "Properties") else {
                continue;
            };
            let name = properties
                .child(NS, "Name")
                .map(|name| leaf_text(name.element))
                .transpose()?
                .filter(|name| !name.is_empty())
                .or_else(|| {
                    item.element.attributes().iter().find_map(|attribute| {
                    matches!(attribute.kind(), AttributeKind::Ordinary(key) if key.raw() == "id")
                        .then(|| attribute.value().to_owned())
                })
                });
            for tag in ["Title", "ToolTip"] {
                if let Some(property) = properties.child(NS, tag)
                    && property.child(DESIGNER_DATA_CORE, "item").is_some()
                {
                    let name = name
                        .as_deref()
                        .ok_or("localized flowchart item has no name or id".to_string())?;
                    fields.push((format!("Item.{name}.{tag}"), property));
                }
            }
        }
    }
    Ok(template::TemplateFields {
        spreadsheet: None,
        fields,
    })
}

/// Designer XML object-command captions have no confirmed writer path.
fn unsupported_designer_commands(
    root: &XmlElement,
    context: &str,
    scopes: &[&str],
    resource_in_scope: bool,
) -> Result<Vec<String>, String> {
    let Some(objects) = child(designer_metadata_object(root)?, "ChildObjects") else {
        return Ok(Vec::new());
    };
    let directory = nested_metadata_directory(context, "Commands");
    let mut result = Vec::new();
    for command in children(objects).filter(|node| node.name().local() == "Command") {
        let Some(properties) = child(command, "Properties") else {
            continue;
        };
        if !children(properties).any(|field| {
            matches!(
                canonical_field(field.name().local()),
                Some("Synonym" | "ToolTip")
            ) && children(field).next().is_some()
        }) {
            continue;
        }
        let name = child(properties, "Name")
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

pub(crate) struct EdtMetadataMember<'a> {
    pub element: &'a XmlElement,
    pub prefix: String,
    pub scope: NamespaceScope<'a>,
}

pub(crate) fn edt_metadata_members(
    root: &XmlElement,
) -> Result<Vec<EdtMetadataMember<'_>>, String> {
    let mut members = Vec::new();
    let mut pending = vec![(
        root,
        NamespaceScope::default().with_element(root),
        None::<String>,
    )];
    while let Some((parent, scope, prefix)) = pending.pop() {
        for element in children(parent).filter(|element| scope.matches(element, None)) {
            let class = match (
                prefix.is_none(),
                parent.name().local(),
                element.name().local(),
            ) {
                (true, _, "attributes") | (false, "tabularSections", "attributes") => "Attribute",
                (true, _, "addressingAttributes") => "AddressingAttribute",
                (true, _, "columns") => "Column",
                (true, _, "commands") => "Command",
                (true, _, "dimensions") => "Dimension",
                (true, _, "enumValues") => "EnumValue",
                (true, _, "forms") => "Form",
                (true, "Configuration", "languages") if child(element, "name").is_some() => {
                    "Language"
                }
                (true, _, "operations") => "Operation",
                (false, "operations", "parameters") => "Parameter",
                (true, _, "resources") => "Resource",
                (true, _, "standardAttributes")
                | (false, "tabularSections", "standardAttributes") => "StandardAttribute",
                (true, _, "tabularSections") => "TabularSection",
                (true, _, "templates") => "Template",
                (true, _, "urlTemplates") => "URLTemplate",
                (false, "urlTemplates", "methods") => "Method",
                _ => continue,
            };
            let scope = scope.with_element(element);
            let has_fields = class == "Language"
                || children(element).any(|field| edt_metadata_field(field, &scope).is_some());
            let has_members = matches!(class, "TabularSection" | "URLTemplate" | "Operation");
            if !has_fields && !has_members {
                continue;
            }
            let name = unqualified_children(element, &scope, "name")
                .next()
                .map(leaf_text)
                .transpose()?
                .filter(|name| !name.is_empty())
                .ok_or("localized nested descriptor has no name")?;
            let key = field_key(&format!("{class}.{name}"), prefix.as_deref());
            if has_members {
                pending.push((element, scope.clone(), Some(key.clone())));
            }
            if has_fields {
                members.push(EdtMetadataMember {
                    element,
                    prefix: key,
                    scope,
                });
            }
        }
    }
    Ok(members)
}

pub(crate) fn edt_metadata_field(
    field: &XmlElement,
    scope: &NamespaceScope<'_>,
) -> Option<&'static str> {
    if !scope.matches(field, None) {
        return None;
    }
    match field.name().local() {
        "briefInformation" => Some("BriefInformation"),
        "copyright" => Some("Copyright"),
        "detailedInformation" => Some("DetailedInformation"),
        "vendorInformationAddress" => Some("VendorInformationAddress"),
        "objectPresentation" => Some("ObjectPresentation"),
        "extendedObjectPresentation" => Some("ExtendedObjectPresentation"),
        "listPresentation" => Some("ListPresentation"),
        "extendedListPresentation" => Some("ExtendedListPresentation"),
        "recordPresentation" => Some("RecordPresentation"),
        "extendedRecordPresentation" => Some("ExtendedRecordPresentation"),
        "format" => Some("Format"),
        "editFormat" => Some("EditFormat"),
        name => canonical_field(name),
    }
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
        for additional in unqualified_children(attribute, &attribute_scope, "additionalColumns") {
            let additional_scope = attribute_scope.with_element(additional);
            let Some(path) =
                unqualified_children(additional, &additional_scope, "tablePath").next()
            else {
                continue;
            };
            let path_scope = additional_scope.with_element(path);
            if !path_scope.has_type(path, FORM_NS, "DataPath") {
                continue;
            }
            let Some(path) = unqualified_children(path, &path_scope, "segments")
                .last()
                .map(leaf_text)
                .transpose()?
            else {
                continue;
            };
            // The EDT XML stores a qualified path. The model key uses its last segment.
            let Some(table) = path
                .rsplit('.')
                .next()
                .filter(|segment| !segment.is_empty())
            else {
                continue;
            };
            for column in unqualified_children(additional, &additional_scope, "columns") {
                let column_scope = additional_scope.with_element(column);
                if unqualified_children(column, &column_scope, "title")
                    .next()
                    .is_none()
                {
                    continue;
                }
                let attribute_name = edt_form_node_name(attribute, &attribute_scope)?;
                let column_name = edt_form_node_name(column, &column_scope)?;
                properties.push(EdtFormProperty {
                    key: format!("Attribute.{attribute_name}.{table}.{column_name}.Title"),
                    parent: column,
                    tag: "title",
                    scope: column_scope,
                });
            }
        }
        add_edt_dynamic_list_titles(attribute, &attribute_scope, &mut properties)?;
    }
    let mut pending = vec![(root, scope.clone())];
    pending.extend(
        unqualified_children(root, &scope, "autoCommandBar")
            .map(|bar| (bar, scope.with_element(bar))),
    );
    while let Some((parent, scope)) = pending.pop() {
        for item in unqualified_children(parent, &scope, "items") {
            let item_scope = scope.with_element(item);
            let field = item_scope.has_type(item, FORM_NS, "FormField");
            let group = item_scope.has_type(item, FORM_NS, "FormGroup");
            let table = item_scope.has_type(item, FORM_NS, "Table");
            if table {
                for addition in unqualified_children(item, &item_scope, "searchStringAddition") {
                    add_edt_form_item_title(
                        addition,
                        item_scope.with_element(addition),
                        &mut properties,
                    )?;
                }
                for addition in unqualified_children(item, &item_scope, "searchControlAddition") {
                    let addition_scope = item_scope.with_element(addition);
                    let kind = unqualified_children(addition, &addition_scope, "type")
                        .next()
                        .map(leaf_text)
                        .transpose()?;
                    if kind.as_deref() == Some("SearchControlAddition") {
                        add_edt_form_item_title(addition, addition_scope, &mut properties)?;
                    }
                }
                pending.extend(
                    unqualified_children(item, &item_scope, "autoCommandBar")
                        .map(|bar| (bar, item_scope.with_element(bar))),
                );
            }
            if field
                || group
                || table
                || ["Button", "Decoration"]
                    .iter()
                    .any(|kind| item_scope.has_type(item, FORM_NS, kind))
            {
                for tooltip in unqualified_children(item, &item_scope, "extendedTooltip") {
                    add_edt_form_item_title(
                        tooltip,
                        item_scope.with_element(tooltip),
                        &mut properties,
                    )?;
                }
            }
            if field {
                for (tag, property) in [
                    ("footerText", "FooterText"),
                    ("warningOnEdit", "WarningOnEdit"),
                ] {
                    if unqualified_children(item, &item_scope, tag)
                        .next()
                        .is_none()
                    {
                        continue;
                    }
                    let name = edt_form_node_name(item, &item_scope)?;
                    properties.push(EdtFormProperty {
                        key: format!("Item.{name}.{property}"),
                        parent: item,
                        tag,
                        scope: item_scope.clone(),
                    });
                }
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
                    let input = extension_scope.has_type(extension, FORM_NS, "InputFieldExtInfo");
                    let label = extension_scope.has_type(extension, FORM_NS, "LabelFieldExtInfo");
                    let image = extension_scope.has_type(extension, FORM_NS, "ImageFieldExtInfo");
                    for (tag, property, supported) in [
                        ("format", "Format", input || label),
                        ("editFormat", "EditFormat", true),
                        ("inputHint", "InputHint", input),
                        ("nonselectedPictureText", "NonselectedPictureText", image),
                    ] {
                        if !supported
                            || unqualified_children(extension, &extension_scope, tag)
                                .next()
                                .is_none()
                        {
                            continue;
                        }
                        let name = edt_form_node_name(item, &item_scope)?;
                        properties.push(EdtFormProperty {
                            key: format!("Item.{name}.{property}"),
                            parent: extension,
                            tag,
                            scope: extension_scope.clone(),
                        });
                    }
                }
            } else if item_scope.has_type(item, FORM_NS, "Decoration") {
                for extension in unqualified_children(item, &item_scope, "extInfo") {
                    let extension_scope = item_scope.with_element(extension);
                    let tag = "nonselectedPictureText";
                    if extension_scope.has_type(extension, FORM_NS, "PictureDecorationExtInfo")
                        && unqualified_children(extension, &extension_scope, tag)
                            .next()
                            .is_some()
                    {
                        let name = edt_form_node_name(item, &item_scope)?;
                        properties.push(EdtFormProperty {
                            key: format!("Item.{name}.NonselectedPictureText"),
                            parent: extension,
                            tag,
                            scope: extension_scope,
                        });
                    }
                }
            } else if group {
                for ext_info in unqualified_children(item, &item_scope, "extInfo") {
                    let ext_scope = item_scope.with_element(ext_info);
                    let usual = ext_scope.has_type(ext_info, FORM_NS, "UsualGroupExtInfo");
                    let page = ext_scope.has_type(ext_info, FORM_NS, "PageGroupExtInfo");
                    for (tag, property) in [
                        (
                            "collapsedRepresentationTitle",
                            "CollapsedRepresentationTitle",
                        ),
                        ("format", "Format"),
                    ] {
                        if !(usual || page && tag == "format")
                            || unqualified_children(ext_info, &ext_scope, tag)
                                .next()
                                .is_none()
                        {
                            continue;
                        }
                        let name = edt_form_node_name(item, &item_scope)?;
                        properties.push(EdtFormProperty {
                            key: format!("Item.{name}.{property}"),
                            parent: ext_info,
                            tag,
                            scope: ext_scope.clone(),
                        });
                    }
                }
            }
            pending.push((item, item_scope));
        }
    }
    Ok(properties)
}

fn add_edt_form_item_title<'a>(
    item: &'a XmlElement,
    scope: NamespaceScope<'a>,
    properties: &mut Vec<EdtFormProperty<'a>>,
) -> Result<(), String> {
    if unqualified_children(item, &scope, "title").next().is_some() {
        let name = edt_form_node_name(item, &scope)?;
        properties.push(EdtFormProperty {
            key: format!("Item.{name}.Title"),
            parent: item,
            tag: "title",
            scope,
        });
    }
    Ok(())
}

fn add_edt_dynamic_list_titles<'a>(
    attribute: &'a XmlElement,
    scope: &NamespaceScope<'a>,
    properties: &mut Vec<EdtFormProperty<'a>>,
) -> Result<(), String> {
    const FORM_NS: &str = "http://g5.1c.ru/v8/dt/form";
    const SCHEMA_NS: &str = "http://g5.1c.ru/v8/dt/data-composition-system/schema";
    for extension in unqualified_children(attribute, scope, "extInfo") {
        let extension_scope = scope.with_element(extension);
        if !extension_scope.has_type(extension, FORM_NS, "DynamicListExtInfo") {
            continue;
        }
        let mut add = |item: &'a XmlElement,
                       item_scope: &NamespaceScope<'a>,
                       tag,
                       key: String|
         -> Result<(), String> {
            if let Some((value, value_scope)) = edt_dcs_local_value(item, item_scope, tag) {
                let name = edt_form_node_name(attribute, scope)?;
                properties.push(EdtFormProperty {
                    key: format!("Attribute.{name}.{key}.LocalValue.Content"),
                    parent: value,
                    tag: "content",
                    scope: value_scope,
                });
            }
            Ok(())
        };
        // FormFeatureKeyComputer uses named fields and calculated paths, but nested
        // data sets keep their position in the same fields collection.
        for (index, field) in
            unqualified_children(extension, &extension_scope, "fields").enumerate()
        {
            let field_scope = extension_scope.with_element(field);
            let field_key =
                if field_scope.has_type(field, SCHEMA_NS, "DataCompositionSchemaDataSetField") {
                    let Some(name) = unqualified_children(field, &field_scope, "field")
                        .next()
                        .map(leaf_text)
                        .transpose()?
                        .filter(|name| !name.is_empty())
                    else {
                        continue;
                    };
                    format!("Field.{name}")
                } else if field_scope.has_type(
                    field,
                    SCHEMA_NS,
                    "DataCompositionSchemaNestedDataSet",
                ) {
                    format!("Fields.{index}")
                } else {
                    continue;
                };
            add(field, &field_scope, "title", format!("{field_key}.Title"))?;
            for (index, choice) in
                unqualified_children(field, &field_scope, "availableValues").enumerate()
            {
                add(
                    choice,
                    &field_scope.with_element(choice),
                    "presentation",
                    format!("{field_key}.AvailableValues.{index}.Presentation"),
                )?;
            }
        }
        for calculated in unqualified_children(extension, &extension_scope, "calculatedFields") {
            let calculated_scope = extension_scope.with_element(calculated);
            if let Some(path) = unqualified_children(calculated, &calculated_scope, "dataPath")
                .next()
                .map(leaf_text)
                .transpose()?
                .filter(|path| !path.is_empty())
            {
                add(
                    calculated,
                    &calculated_scope,
                    "title",
                    format!("Calc.{path}.Title"),
                )?;
            }
        }
        for (index, parameter) in
            unqualified_children(extension, &extension_scope, "parameters").enumerate()
        {
            let parameter_scope = extension_scope.with_element(parameter);
            if parameter.attributes().iter().any(|attribute| {
                matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.local() == "type")
            }) && !parameter_scope.has_type(parameter, SCHEMA_NS, "DataCompositionSchemaParameter") {
                continue;
            }
            add(
                parameter,
                &parameter_scope,
                "title",
                format!("Parameters.{index}.Title"),
            )?;
        }
    }
    Ok(())
}

fn edt_dcs_local_value<'a>(
    item: &'a XmlElement,
    scope: &NamespaceScope<'a>,
    tag: &'static str,
) -> Option<(&'a XmlElement, NamespaceScope<'a>)> {
    let title = unqualified_children(item, scope, tag).next()?;
    let title_scope = scope.with_element(title);
    let value = unqualified_children(title, &title_scope, "localValue").next()?;
    let value_scope = title_scope.with_element(value);
    unqualified_children(value, &value_scope, "content")
        .next()
        .map(|_| (value, value_scope.clone()))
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
    field_name: impl Fn(&XmlElement) -> Option<&'static str>,
) -> Result<(), String> {
    let mut localized: Fields = BTreeMap::new();
    for field in children(element) {
        let Some(name) = field_name(field) else {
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
