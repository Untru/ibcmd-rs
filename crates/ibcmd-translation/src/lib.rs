//! Storage formats and ordered lookup for 1C translation projects.

mod bsl;
mod bsl_model;
mod edt_languages;
mod interface;
mod inventory;
mod model_tree;
mod properties;
mod settings;
mod template;
mod xml_apply;

pub use bsl::{
    NstrError, NstrFinding, NstrOptions, NstrOrigin, NstrPlaceholderPolicy, NstrStatus,
    NstrTranslation, preview_nstr, translate_nstr,
};
pub use bsl_model::{
    BslCommonModule, BslModelChange, BslModelDiagnostic, BslModelError, BslModelModule,
    BslModelOptions, BslModelOutput, BslModelReference, BslModelVariableRename,
    translate_bsl_model,
};
pub use edt_languages::{apply_edt_languages, is_edt_language_manifest};
pub use interface::{InterfacePart, InterfaceSelection};
pub use inventory::{
    DictionaryLocation, Inventory, PreviewEntry, PreviewOptions, PreviewStatus,
    TranslationLocation, preview, preview_interface,
};
pub use model_tree::{
    ModelTreeChange, ModelTreeDiagnostic, ModelTreeInput, ModelTreeOptions, ModelTreeOutput,
    translate_model_trees,
};
pub use settings::{StoragePreferences, fills_empty_nstr_translations};
pub use xml_apply::{XmlTranslation, apply_xml_translations, validate_interface_languages};

use quick_xml::Reader;
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::Event;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Domain {
    Interface,
    Model,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Storage {
    Context,
    Common,
    CamelCase,
    LegacyCommon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCase {
    Exact,
    Folded,
    LanguageToolContext { case_sensitive: bool },
}

#[derive(Debug)]
pub struct DictionaryError {
    pub path: PathBuf,
    pub line: Option<usize>,
    reason: String,
}

impl DictionaryError {
    fn file(path: &Path, reason: impl Into<String>) -> Self {
        Self {
            path: path.to_owned(),
            line: None,
            reason: reason.into(),
        }
    }

    fn at(path: &Path, line: usize, reason: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            ..Self::file(path, reason)
        }
    }
}

impl fmt::Display for DictionaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path.display())?;
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
        }
        write!(f, ": {}", self.reason)
    }
}

impl Error for DictionaryError {}

#[derive(Debug)]
pub struct TranslationEntry {
    pub file: PathBuf,
    pub line: usize,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Hash, PartialEq, Eq)]
struct IndexKey {
    domain: Domain,
    storage: Storage,
    language: String,
    resource: Option<String>,
    text: String,
}

#[derive(Default)]
pub struct DictionaryProject {
    owner: String,
    languages: Vec<edt_languages::LanguageManifest>,
    interface_contexts: HashMap<String, HashSet<String>>,
    entries: Vec<TranslationEntry>,
    key_separators: Vec<Box<[usize]>>,
    exact: HashMap<IndexKey, Vec<usize>>,
    folded: HashMap<IndexKey, Vec<usize>>,
}

impl DictionaryProject {
    /// Read a project without writing to it. Embedded dictionaries use the
    /// supplied project name. External language projects declare their owner
    /// in DT-INF/DEPENDENT.PMF.
    pub fn read(root: &Path, embedded_owner: &str) -> Result<Self, DictionaryError> {
        require_directory(root)?;
        let owner = project_owner(root, embedded_owner)?;
        let src = root.join("src");
        let mut files = Vec::new();
        collect_files(&src, &mut files)?;
        Self::parse(&src, owner, files, read_text)
    }

    /// Read an immutable dictionary snapshot through the same parsers as the
    /// directory reader. The root is used only for diagnostic provenance.
    pub fn read_snapshot(
        root: &Path,
        files: &BTreeMap<String, Vec<u8>>,
        embedded_owner: &str,
    ) -> Result<Self, DictionaryError> {
        let manifest = root.join("DT-INF/DEPENDENT.PMF");
        let owner = match files.get("DT-INF/DEPENDENT.PMF") {
            Some(bytes) => manifest_owner(&manifest, &dictionary_text(&manifest, bytes)?),
            None if !embedded_owner.is_empty() => Ok(embedded_owner.to_owned()),
            None => Err(DictionaryError::file(&manifest, "missing dictionary owner")),
        }?;
        let mut input = BTreeMap::new();
        for (relative, bytes) in files {
            if relative.starts_with("src/") {
                let path = ibcmd_xml::source_tree::SourcePath::new(relative)
                    .map_err(|error| DictionaryError::file(root, error.to_string()))?;
                if path.as_str() != relative {
                    return Err(DictionaryError::file(root, "noncanonical dictionary path"));
                }
                input.insert(root.join(relative), bytes);
            }
        }
        Self::parse(
            &root.join("src"),
            owner,
            input.keys().cloned().collect(),
            |path| dictionary_text(path, input[path]),
        )
    }

    fn parse(
        src: &Path,
        owner: String,
        mut files: Vec<PathBuf>,
        text_at: impl Fn(&Path) -> Result<String, DictionaryError>,
    ) -> Result<Self, DictionaryError> {
        files.sort();
        let mut languages = Vec::new();
        let mut manifests = Vec::new();
        for path in &files {
            if path.extension().and_then(|part| part.to_str()) == Some("tlx") {
                let xml = text_at(path)?;
                languages.push(read_language(path, &xml)?);
                let relative = path.strip_prefix(src).expect("files collected below src");
                if let Some(slot) = edt_languages::language_slot(relative) {
                    manifests.push(edt_languages::LanguageManifest {
                        slot: slot.to_owned(),
                        path: path.clone(),
                        xml,
                    });
                }
            }
        }
        let mut project = Self {
            owner,
            languages: manifests,
            ..Self::default()
        };
        for path in files {
            let Some(extension) = path.extension().and_then(|part| part.to_str()) else {
                continue;
            };
            match extension {
                "tlx" => (),
                "nstr" | "po" | "dict-regex" => {
                    return Err(DictionaryError::file(
                        &path,
                        format!("unsupported dictionary format .{extension}"),
                    ));
                }
                "lstr" | "trans" | "lsdict" | "dict" | "properties" => {
                    let text = text_at(&path)?;
                    let text = properties::normalize(&text);
                    let format = FileFormat::detect(&path, extension, &text)?;
                    let relative = path.strip_prefix(src).expect("files collected below src");
                    let (language, resource) =
                        file_identity(&path, relative, format.storage, &languages)?;
                    if format.domain == Domain::Interface
                        && format.storage == Storage::Context
                        && let Some(resource) = &resource
                    {
                        project
                            .interface_contexts
                            .entry(language.clone())
                            .or_default()
                            .insert(resource.clone());
                    }
                    for property in properties::parse(&path, &text, extension == "lstr")? {
                        let key = IndexKey {
                            domain: format.domain,
                            storage: format.storage,
                            language: language.clone(),
                            resource: resource.clone(),
                            text: normalize_key(format.storage, &property.key, KeyCase::Exact),
                        };
                        let folded_key = IndexKey {
                            domain: key.domain,
                            storage: key.storage,
                            language: key.language.clone(),
                            resource: key.resource.clone(),
                            text: normalize_key(format.storage, &key.text, KeyCase::Folded),
                        };
                        let index = project.entries.len();
                        project.entries.push(TranslationEntry {
                            file: path.clone(),
                            line: property.line,
                            key: property.key,
                            value: property.value,
                        });
                        project
                            .key_separators
                            .push(property.key_separators.into_boxed_slice());
                        project.exact.entry(key).or_default().push(index);
                        project.folded.entry(folded_key).or_default().push(index);
                    }
                }
                _ => (),
            }
        }
        Ok(project)
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }
}

pub(crate) fn has_interface_context(
    projects: &[DictionaryProject],
    owners: &[&str],
    language: &str,
    resource: &str,
) -> bool {
    projects.iter().any(|project| {
        owners.contains(&project.owner.as_str())
            && project
                .interface_contexts
                .get(language)
                .is_some_and(|resources| resources.contains(resource))
    })
}

pub struct Lookup<'a> {
    pub domain: Domain,
    pub language: &'a str,
    /// Owner names in lookup order, for example an extension then its base.
    pub owners: &'a [&'a str],
    /// Storage classes in lookup order. Export-equivalent interface lookup can
    /// request context alone, whereas a model profile can include common data.
    pub storages: &'a [Storage],
    pub key_case: KeyCase,
    /// Resource path beneath src without a suffix or extension, then entry key.
    pub context: Option<(&'a str, &'a str)>,
    pub source: &'a str,
}

#[derive(Debug)]
pub enum Outcome<'a> {
    Missing,
    Empty(Vec<&'a TranslationEntry>),
    Translated(&'a TranslationEntry),
    Conflict(Vec<&'a TranslationEntry>),
}

/// Projects of the same owner are searched in the supplied order within each
/// storage class. Conflicting values within one rank stop the lookup. Empty
/// records are returned separately if no later rank yields a value.
pub fn resolve<'a>(projects: &'a [DictionaryProject], lookup: &Lookup<'_>) -> Outcome<'a> {
    let mut empty = Vec::new();
    for &owner in lookup.owners {
        for &storage in lookup.storages {
            let native_context = storage == Storage::Context
                && matches!(lookup.key_case, KeyCase::LanguageToolContext { .. });
            let key_case = match lookup.key_case {
                KeyCase::LanguageToolContext {
                    case_sensitive: false,
                } if native_context => KeyCase::Folded,
                KeyCase::LanguageToolContext { .. } => KeyCase::Exact,
                case => case,
            };
            let (resource, text) = match (storage, lookup.context) {
                (Storage::Context, Some((resource, key))) => (Some(resource.to_owned()), key),
                (Storage::Context, None) => continue,
                (Storage::Common | Storage::CamelCase | Storage::LegacyCommon, _) => {
                    (None, lookup.source)
                }
            };
            let key = IndexKey {
                domain: lookup.domain,
                storage,
                language: lookup.language.to_ascii_lowercase(),
                resource,
                text: normalize_key(storage, text, key_case),
            };
            for project in projects.iter().filter(|project| project.owner == owner) {
                let index = if key_case == KeyCase::Folded {
                    &project.folded
                } else {
                    &project.exact
                };
                let Some(matches) = index.get(&key) else {
                    continue;
                };
                if native_context
                    && let Some((&last, previous)) = matches.split_last()
                    && !previous.is_empty()
                {
                    if previous
                        .iter()
                        .any(|&index| project.key_separators[index] != project.key_separators[last])
                    {
                        return Outcome::Conflict(
                            matches
                                .iter()
                                .map(|&index| &project.entries[index])
                                .collect(),
                        );
                    }
                    if previous
                        .iter()
                        .all(|&index| project.entries[index].file == project.entries[last].file)
                    {
                        // EDT loads each segmented context key in file order.
                        let entry = &project.entries[last];
                        if !entry.value.is_empty() {
                            return Outcome::Translated(entry);
                        }
                        empty.push(entry);
                        continue;
                    }
                }
                let mut entries = matches.iter().map(|&index| &project.entries[index]);
                let Some(first) = entries.find(|entry| !entry.value.is_empty()) else {
                    empty.extend(matches.iter().map(|&index| &project.entries[index]));
                    continue;
                };
                if entries.any(|entry| !entry.value.is_empty() && entry.value != first.value) {
                    return Outcome::Conflict(
                        matches
                            .iter()
                            .map(|&index| &project.entries[index])
                            .collect(),
                    );
                }
                return Outcome::Translated(first);
            }
        }
    }
    if empty.is_empty() {
        Outcome::Missing
    } else {
        Outcome::Empty(empty)
    }
}

struct FileFormat {
    domain: Domain,
    storage: Storage,
}

impl FileFormat {
    fn detect(path: &Path, extension: &str, text: &str) -> Result<Self, DictionaryError> {
        let mut header = None;
        for (index, line) in text.lines().enumerate() {
            let line = line.trim_start_matches(properties::is_separator_space);
            if let Some(value) = line.strip_prefix("#Translations for:") {
                let value = value.trim();
                if header.is_some_and(|(_, previous)| previous != value) {
                    return Err(DictionaryError::at(
                        path,
                        index + 1,
                        "conflicting storage headers",
                    ));
                }
                header.get_or_insert((index + 1, value));
            } else if !line.is_empty() && !line.starts_with(['#', '!']) {
                break;
            }
        }
        let (domain, storage) = match (extension, header.map(|(_, value)| value)) {
            ("lstr", None | Some("interface")) | ("properties", Some("interface")) => {
                (Domain::Interface, Storage::Context)
            }
            ("trans", None | Some("model")) | ("properties", Some("model")) => {
                (Domain::Model, Storage::Context)
            }
            ("lsdict", None | Some("common-interface")) => (Domain::Interface, Storage::Common),
            ("dict", None | Some("common")) => (Domain::Model, Storage::Common),
            ("dict", Some("common-camelcase")) => (Domain::Model, Storage::CamelCase),
            ("dict", Some("common-legacy")) => (Domain::Model, Storage::LegacyCommon),
            _ => match header {
                Some((line, _)) => {
                    return Err(DictionaryError::at(
                        path,
                        line,
                        "unrecognized storage header for dictionary format",
                    ));
                }
                None => {
                    return Err(DictionaryError::file(
                        path,
                        "unrecognized storage header for dictionary format",
                    ));
                }
            },
        };
        Ok(Self { domain, storage })
    }
}

fn language_code(code: &str) -> bool {
    let mut parts = code.split(['-', '_']);
    parts.next().is_some_and(|first| {
        (2..=3).contains(&first.len()) && first.bytes().all(|c| c.is_ascii_alphabetic())
    }) && parts.all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric()))
}

fn normalize_key(storage: Storage, text: &str, key_case: KeyCase) -> String {
    let text = match storage {
        Storage::Context => text,
        Storage::Common | Storage::CamelCase | Storage::LegacyCommon => {
            text.trim_matches(|c| c <= ' ')
        }
    };
    match key_case {
        KeyCase::Folded => text.chars().map(fold_char).collect(),
        _ => text.to_owned(),
    }
}

fn fold_char(c: char) -> char {
    // Language Tool's case-insensitive dictionary compares individual
    // characters. Full case mappings that expand to a string are unsuitable.
    let mut uppercase = c.to_uppercase();
    let first = uppercase.next().expect("case mapping is nonempty");
    let upper = if uppercase.next().is_some() { c } else { first };
    upper
        .to_lowercase()
        .next()
        .expect("case mapping is nonempty")
}

fn file_identity(
    path: &Path,
    relative: &Path,
    storage: Storage,
    languages: &[String],
) -> Result<(String, Option<String>), DictionaryError> {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| DictionaryError::file(path, "dictionary needs a Unicode file name"))?;
    let declared = languages
        .iter()
        .filter_map(|lang| {
            let suffix = format!("_{lang}");
            let end = stem.len().checked_sub(suffix.len())?;
            let tail = stem.get(end..)?;
            tail.eq_ignore_ascii_case(&suffix)
                .then_some((&stem[..end], lang.as_str()))
        })
        .max_by_key(|(_, lang)| lang.len());
    let (base, code) = declared
        .or_else(|| stem.rsplit_once('_'))
        .filter(|(base, lang)| !base.is_empty() && language_code(lang))
        .ok_or_else(|| {
            DictionaryError::file(path, "missing or invalid dictionary language suffix")
        })?;
    let resource = if storage == Storage::Context {
        let mut parts = Vec::new();
        for segment in relative.parent().expect("relative file path has a parent") {
            parts.push(segment.to_str().ok_or_else(|| {
                DictionaryError::file(path, "context path contains a non-Unicode component")
            })?);
        }
        parts.push(base);
        Some(parts.join("/"))
    } else {
        None
    };
    Ok((code.to_ascii_lowercase(), resource))
}

fn read_language(path: &Path, text: &str) -> Result<String, DictionaryError> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut root_seen = false;
    let mut depth = 0_u32;
    let mut language = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) if depth == 0 => {
                if root_seen || tag.local_name().as_ref() != b"V8TranslateLanguage" {
                    return Err(DictionaryError::file(path, "unexpected TLX root"));
                }
                root_seen = true;
                depth = 1;
            }
            Ok(Event::Start(tag)) if depth == 1 && tag.local_name().as_ref() == b"languageCode" => {
                reader.config_mut().trim_text(false);
                let code = read_language_code(&mut reader, path)?;
                reader.config_mut().trim_text(true);
                if language.is_some() || !language_code(&code) {
                    return Err(DictionaryError::file(
                        path,
                        "invalid or repeated languageCode in TLX",
                    ));
                }
                language = Some(code);
            }
            Ok(Event::Start(_)) => depth += 1,
            Ok(Event::End(_)) => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| DictionaryError::file(path, "unexpected end element in TLX"))?
            }
            Ok(Event::DocType(_)) => {
                return Err(DictionaryError::file(path, "DOCTYPE is unsupported in TLX"));
            }
            Ok(Event::Empty(_)) if depth == 0 => {
                return Err(DictionaryError::file(
                    path,
                    "unexpected top-level element in TLX",
                ));
            }
            Ok(Event::Empty(tag)) if depth == 1 && tag.local_name().as_ref() == b"languageCode" => {
                return Err(DictionaryError::file(
                    path,
                    "invalid or repeated languageCode in TLX",
                ));
            }
            Ok(Event::Text(text)) if depth == 0 && !text.as_ref().is_empty() => {
                return Err(DictionaryError::file(path, "text outside the TLX root"));
            }
            Ok(Event::CData(_) | Event::GeneralRef(_)) if depth == 0 => {
                return Err(DictionaryError::file(path, "text outside the TLX root"));
            }
            Ok(Event::Eof) => {
                return language.filter(|_| depth == 0).ok_or_else(|| {
                    DictionaryError::file(path, "missing languageCode or unclosed TLX")
                });
            }
            Err(err) => return Err(DictionaryError::file(path, err.to_string())),
            _ => (),
        }
    }
}

fn read_language_code(reader: &mut Reader<&[u8]>, path: &Path) -> Result<String, DictionaryError> {
    let mut code = String::new();
    let xml_error = |error: quick_xml::Error| DictionaryError::file(path, error.to_string());
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Text(text) => {
                code.push_str(&text.decode().map_err(|error| xml_error(error.into()))?)
            }
            Event::GeneralRef(reference) => {
                if let Some(character) = reference.resolve_char_ref().map_err(xml_error)? {
                    code.push(character);
                } else {
                    let name = reference
                        .decode()
                        .map_err(|error| xml_error(error.into()))?;
                    code.push_str(resolve_xml_entity(&name).ok_or_else(|| {
                        DictionaryError::file(
                            path,
                            format!("unrecognized XML reference &{name}; in languageCode"),
                        )
                    })?);
                }
            }
            Event::End(_) => return Ok(code),
            _ => {
                return Err(DictionaryError::file(
                    path,
                    "languageCode in TLX must contain only text and XML references",
                ));
            }
        }
    }
}

fn project_owner(root: &Path, embedded_owner: &str) -> Result<String, DictionaryError> {
    let manifest_directory = root.join("DT-INF");
    let manifest = manifest_directory.join("DEPENDENT.PMF");
    match fs::symlink_metadata(&manifest) {
        Ok(metadata) if metadata.is_file() && !metadata.is_symlink() => {
            require_directory(&manifest_directory)?;
            manifest_owner(&manifest, &read_text(&manifest)?)
        }
        Ok(_) => Err(DictionaryError::file(
            &manifest,
            "expected a regular manifest file",
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound && !embedded_owner.is_empty() => {
            Ok(embedded_owner.to_owned())
        }
        Err(err) => Err(DictionaryError::file(&manifest, err.to_string())),
    }
}

fn manifest_owner(path: &Path, text: &str) -> Result<String, DictionaryError> {
    let mut lines = text
        .lines()
        .filter_map(|line| line.strip_prefix("Parent-Project:"));
    let owner = lines.next().map(str::trim).filter(|name| !name.is_empty());
    match (owner, lines.next()) {
        (Some(owner), None) => Ok(owner.to_owned()),
        _ => Err(DictionaryError::file(
            path,
            "expected one Parent-Project entry",
        )),
    }
}

fn require_directory(path: &Path) -> Result<(), DictionaryError> {
    let info =
        fs::symlink_metadata(path).map_err(|err| DictionaryError::file(path, err.to_string()))?;
    if info.is_dir() && !info.is_symlink() {
        Ok(())
    } else {
        Err(DictionaryError::file(
            path,
            "expected a regular dictionary directory",
        ))
    }
}

fn collect_files(src: &Path, files: &mut Vec<PathBuf>) -> Result<(), DictionaryError> {
    let mut pending = vec![src.to_owned()];
    while let Some(directory) = pending.pop() {
        require_directory(&directory)?;
        let entries = fs::read_dir(&directory)
            .map_err(|err| DictionaryError::file(&directory, err.to_string()))?;
        for entry in entries {
            let entry = entry.map_err(|err| DictionaryError::file(&directory, err.to_string()))?;
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(|err| DictionaryError::file(&path, err.to_string()))?;
            if kind.is_symlink() {
                return Err(DictionaryError::file(
                    &path,
                    "symbolic link in dictionary project",
                ));
            }
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                files.push(path);
            }
        }
    }
    Ok(())
}

fn read_text(path: &Path) -> Result<String, DictionaryError> {
    let bytes = fs::read(path).map_err(|err| DictionaryError::file(path, err.to_string()))?;
    dictionary_text(path, &bytes)
}

fn dictionary_text(path: &Path, bytes: &[u8]) -> Result<String, DictionaryError> {
    let text =
        std::str::from_utf8(bytes).map_err(|err| DictionaryError::file(path, err.to_string()))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text).to_owned())
}
