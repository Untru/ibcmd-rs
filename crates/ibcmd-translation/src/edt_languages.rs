//! Project Language Tool's .tlx resources into EDT language objects.
use crate::DictionaryProject;
use crate::inventory::{child, children, leaf_text};
use ibcmd_core::{identity::ObjectUuid, source_policy::SourceOperationPolicy};
use ibcmd_xml::source_tree::{SourceEntry, SourceTree};
use ibcmd_xml::{
    AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlText, XmlWriter,
};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(crate) struct LanguageManifest {
    pub(crate) slot: String,
    pub(crate) path: PathBuf,
    pub(crate) xml: String,
}

// EDT's importer looks for src/Languages/<folder>/<folder>.tlx.
pub(crate) fn language_slot(relative_to_src: &Path) -> Option<&str> {
    let name = relative_to_src.file_stem()?.to_str()?;
    let folder = relative_to_src.parent()?;
    (relative_to_src.extension()? == "tlx"
        && folder.file_name()? == name
        && folder.parent()? == Path::new("Languages"))
    .then_some(name)
}

/// Whether an EDT source path names a Language Tool language manifest.
pub fn is_edt_language_manifest(path: &str) -> bool {
    path.strip_prefix("src/")
        .and_then(|relative| language_slot(Path::new(relative)))
        .is_some()
}

/// Import language metadata for a project's own manifests and its external
/// dictionaries. Translation options in .tlx belong to Language Tool, while
/// UUIDs, synonyms and adoption controls belong in the configuration model.
pub fn apply_edt_languages<'a>(
    tree: &'a SourceTree,
    projects: &[DictionaryProject],
    owner: &str,
) -> Result<Cow<'a, SourceTree>, String> {
    let mut files = BTreeMap::new();
    for project in projects.iter().filter(|project| project.owner() == owner) {
        for manifest in &project.languages {
            files
                .entry(manifest.slot.as_str())
                .or_insert_with(|| (manifest.path.as_path(), manifest.xml.as_bytes()));
        }
    }
    for file in tree.entries() {
        let Some(relative) = file.path().as_str().strip_prefix("src/") else {
            continue;
        };
        if let Some(slot) = language_slot(Path::new(relative)) {
            files
                .entry(slot)
                .or_insert((Path::new(file.path().as_str()), file.bytes()));
        }
    }
    if files.is_empty() {
        return Ok(Cow::Borrowed(tree));
    }
    let mut languages = BTreeMap::new();
    for (path, bytes) in files.into_values() {
        let (name, element) =
            language_element(bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        if languages.insert(name.clone(), element).is_some() {
            return Err(format!(
                "{}: repeated TLX language name {name:?}",
                path.display()
            ));
        }
    }
    let configuration = tree
        .entries()
        .iter()
        .find(|file| file.path().as_str() == "src/Configuration/Configuration.mdo")
        .ok_or("missing EDT Configuration.mdo for .tlx languages")?;
    let document =
        XmlReader::from_slice(configuration.bytes()).map_err(|error| error.to_string())?;
    let root = document.root();
    let mut nodes = root.children().to_vec();
    let mut insert_at = nodes.len();
    for (index, node) in nodes.iter_mut().enumerate() {
        let XmlNode::Element(element) = node else {
            continue;
        };
        if element.name().raw() != "languages" {
            continue;
        }
        insert_at = index + 1;
        if let Some(name) = child(element, "name").map(leaf_text).transpose()?
            && let Some(replacement) = languages.remove(&name)
            && !ibcmd_xml::source_elements_equal(element, &replacement)
        {
            *element = replacement;
        }
    }
    let indent = if configuration
        .bytes()
        .windows(2)
        .any(|window| window == b"\r\n")
    {
        "\r\n  "
    } else {
        "\n  "
    };
    nodes.splice(
        insert_at..insert_at,
        languages.into_values().flat_map(|language| {
            [
                XmlNode::Text(XmlText::new(indent)),
                XmlNode::Element(language),
            ]
        }),
    );
    if nodes == root.children() {
        return Ok(Cow::Borrowed(tree));
    }
    let root = root.with_children(nodes);
    validate_language_ids(&root)?;
    let bytes = XmlWriter::to_vec_with_policy(
        &document.with_root(root),
        LexicalPolicy::Preserve,
        SourceOperationPolicy::Source,
    )
    .map_err(|error| error.to_string())?;
    let replacement = SourceEntry::from_bytes(configuration.path().clone(), bytes)
        .map_err(|error| error.to_string())?;
    let entries = tree
        .entries()
        .iter()
        .map(|entry| {
            if entry.path() == replacement.path() {
                replacement.clone()
            } else {
                entry.clone()
            }
        })
        .collect();
    SourceTree::new(entries)
        .map(Cow::Owned)
        .map_err(|error| error.to_string())
}

fn language_element(bytes: &[u8]) -> Result<(String, XmlElement), String> {
    let document = XmlReader::from_slice(bytes).map_err(|error| error.to_string())?;
    let root = document.root();
    if root.name().local() != "V8TranslateLanguage" {
        return Err("expected a V8TranslateLanguage manifest".into());
    }
    let name = leaf_text(child(root, "name").ok_or("missing TLX language name")?)?;
    let code = leaf_text(child(root, "languageCode").ok_or("missing TLX languageCode")?)?;
    if name.trim().is_empty() || !crate::language_code(&code) {
        return Err("invalid TLX language name or languageCode".into());
    }
    let mut attributes = Vec::new();
    for key in ["uuid", "extendedConfigurationObject"] {
        if let Some(attribute) = root.attributes().iter().find(|attribute| {
            matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.raw() == key)
        }) {
            ObjectUuid::parse(attribute.value()).map_err(|error| error.to_string())?;
            attributes.push(attribute.clone());
        } else if key == "uuid" {
            return Err("missing TLX language UUID".into());
        }
    }
    let mut fields = Vec::new();
    for element in children(root) {
        match element.name().raw() {
            "name" | "languageCode" | "synonym" | "comment" | "objectBelonging" => {
                fields.push(XmlNode::Element(element.clone()));
            }
            "extension" => {
                // The xsi:type QName may use a namespace declared on the TLX
                // root. Keep that context when moving the extension subtree.
                let mut attributes = element.attributes().to_vec();
                attributes.extend(
                    root.attributes()
                        .iter()
                        .filter(|attr| {
                            matches!(attr.kind(), AttributeKind::Namespace(Some(_)))
                                && !element
                                    .attributes()
                                    .iter()
                                    .any(|other| other.kind() == attr.kind())
                        })
                        .cloned(),
                );
                fields.push(XmlNode::Element(XmlElement::with_parts(
                    element.name().clone(),
                    attributes,
                    element.children().to_vec(),
                )));
            }
            _ => (),
        }
    }
    Ok((
        name,
        XmlElement::with_parts(
            QName::new("languages").expect("static XML name"),
            attributes,
            fields,
        ),
    ))
}

fn validate_language_ids(root: &XmlElement) -> Result<(), String> {
    let mut codes = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for language in children(root).filter(|element| element.name().raw() == "languages") {
        if let Some(code) = child(language, "languageCode").map(leaf_text).transpose()?
            && !codes.insert(code.to_ascii_lowercase())
        {
            return Err(format!(
                "duplicate EDT language code {code:?} after applying .tlx"
            ));
        }
        if let Some(attribute) = language.attributes().iter().find(|attribute| {
            matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.raw() == "uuid")
        }) && !ids.insert(ObjectUuid::parse(attribute.value()).map_err(|error| error.to_string())?) {
            return Err(format!("duplicate EDT language UUID {:?} after applying .tlx", attribute.value()));
        }
    }
    Ok(())
}
