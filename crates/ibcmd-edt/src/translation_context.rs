use crate::EdtError;
use ibcmd_xml::source_tree::{SourceKind, SourcePath, classify_source_path};
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranslationSourceFormat {
    Edt,
    DesignerXml,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TranslationResourceKind {
    Metadata,
    Form,
    Flowchart,
    Module,
    Template,
}

/// A resource in the namespace used by external dictionaries. The address
/// is stable across formats. The physical source path retains its own format.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct TranslationResource {
    pub owner: String,
    pub kind: TranslationResourceKind,
    pub dictionary_path: SourcePath,
    /// Designer descriptors can contribute keys to their parent's dictionary.
    pub key_prefix: Option<String>,
}

/// Map recorded configuration paths without loading or converting their bytes.
pub fn translation_resource(
    format: TranslationSourceFormat,
    owner: &str,
    source: &SourcePath,
) -> Result<Option<TranslationResource>, EdtError> {
    if owner.trim().is_empty() {
        return Err(EdtError::new("translation owner is empty"));
    }
    if format == TranslationSourceFormat::DesignerXml
        && let Some((parent, prefix)) = designer_nested_descriptor(source.as_str())
    {
        return Ok(Some(TranslationResource {
            owner: owner.to_owned(),
            kind: TranslationResourceKind::Metadata,
            dictionary_path: SourcePath::new(parent).map_err(EdtError::source)?,
            key_prefix: Some(prefix),
        }));
    }
    let mapped = match format {
        TranslationSourceFormat::Edt => match source.as_str().strip_prefix("src/") {
            Some(path) => edt_resource(path),
            None => None,
        },
        TranslationSourceFormat::DesignerXml => designer_resource(source.as_str()),
    };
    let Some((kind, path)) = mapped else {
        return Ok(None);
    };
    Ok(Some(TranslationResource {
        owner: owner.to_owned(),
        kind,
        dictionary_path: SourcePath::new(path).map_err(EdtError::source)?,
        key_prefix: None,
    }))
}

/// Logical prefix for a form declaration embedded in its owner's metadata.
pub fn nested_form_key_prefix(form: &str) -> String {
    format!("Form.{form}")
}

/// Logical prefix for a template declaration embedded in its owner's metadata.
pub fn nested_template_key_prefix(template: &str) -> String {
    format!("Template.{template}")
}

fn designer_nested_descriptor(path: &str) -> Option<(String, String)> {
    let parts = path.split('/').collect::<Vec<_>>();
    if let [collection, parent, kind @ ("Forms" | "Templates"), file] = parts.as_slice()
        && metadata_collection(collection)
        && let Some(name) = file.strip_suffix(".xml").filter(|name| !name.is_empty())
    {
        let prefix = if *kind == "Forms" {
            nested_form_key_prefix(name)
        } else {
            nested_template_key_prefix(name)
        };
        return Some((format!("{collection}/{parent}/{parent}"), prefix));
    }
    None
}

/// Retain the original physical paths and reject an ambiguous dictionary scope
/// before a caller can build a translation plan.
pub fn translation_resources<'a>(
    format: TranslationSourceFormat,
    owner: &str,
    sources: impl IntoIterator<Item = &'a SourcePath>,
) -> Result<BTreeMap<TranslationResource, SourcePath>, EdtError> {
    let mut resources = BTreeMap::new();
    for source in sources {
        let Some(resource) = translation_resource(format, owner, source)? else {
            continue;
        };
        match resources.entry(resource) {
            Entry::Vacant(entry) => {
                entry.insert(source.clone());
            }
            Entry::Occupied(entry) if entry.get() != source => {
                return Err(EdtError::new(format!(
                    "ambiguous translation resource {}: {} and {}",
                    entry.key().dictionary_path,
                    entry.get(),
                    source,
                )));
            }
            Entry::Occupied(_) => (),
        }
    }
    Ok(resources)
}

fn edt_resource(path: &str) -> Option<(TranslationResourceKind, String)> {
    use TranslationResourceKind::{Form, Metadata, Module, Template};
    if path == "Configuration/Configuration.mdo" {
        return Some((Metadata, "Configuration/Configuration".into()));
    }
    let (directory, file) = path.rsplit_once('/')?;
    let parts = directory.split('/').collect::<Vec<_>>();
    if let Some(name) = file.strip_suffix(".mdo") {
        if parts.last() == Some(&name) && is_subsystem_chain(&parts) {
            return Some((Metadata, format!("{directory}/{name}")));
        }
        return match parts.as_slice() {
            [collection, directory] if *directory == name && metadata_collection(collection) => {
                Some((Metadata, format!("{collection}/{name}/{name}")))
            }
            _ => None,
        };
    }
    if file == "Flowchart.scheme" && matches!(parts.as_slice(), ["BusinessProcesses", _]) {
        return Some((
            TranslationResourceKind::Flowchart,
            format!("{directory}/Flowchart"),
        ));
    }
    if file == "Form.form"
        && (is_form_directory(&parts)
            || matches!(parts.as_slice(), [form @ .., "BaseForm"] if is_form_directory(form)))
    {
        return Some((Form, format!("{directory}/Form")));
    }
    if matches!(file, "Template.mxlx" | "Template.dcs") && is_template_directory(&parts) {
        return Some((Template, format!("{directory}/Template")));
    }
    if file == "ConditionalAppearance.dcssca" && is_form_directory(&parts) {
        return Some((Template, format!("{directory}/ConditionalAppearance")));
    }
    let module = file.strip_suffix(".bsl")?;
    if is_module(&parts, module) {
        Some((Module, format!("{directory}/{module}")))
    } else {
        None
    }
}

fn designer_resource(path: &str) -> Option<(TranslationResourceKind, String)> {
    use TranslationResourceKind::{Form, Metadata, Module, Template};
    if path == "Configuration.xml" {
        return Some((Metadata, "Configuration/Configuration".into()));
    }
    let parts = path.split('/').collect::<Vec<_>>();
    if let [ancestors @ .., "Subsystems", file] = parts.as_slice()
        && is_subsystem_chain(ancestors)
        && let Some(name) = file.strip_suffix(".xml").filter(|name| !name.is_empty())
        && let Some(stem) = path.strip_suffix(".xml")
    {
        return Some((Metadata, format!("{stem}/{name}")));
    }
    if let [collection, file] = parts.as_slice()
        && let Some(name) = file.strip_suffix(".xml")
        && metadata_collection(collection)
    {
        return Some((Metadata, format!("{collection}/{name}/{name}")));
    }
    match parts.as_slice() {
        ["BusinessProcesses", owner, "Ext", "Flowchart.xml"] => Some((
            TranslationResourceKind::Flowchart,
            format!("BusinessProcesses/{owner}/Flowchart"),
        )),
        [directory @ .., "Ext", "Template.xml"] if is_template_directory(directory) => {
            Some((Template, format!("{}/Template", directory.join("/"))))
        }
        [directory @ .., "Ext", "Form.xml"] if is_form_directory(directory) => {
            Some((Form, format!("{}/Form", directory.join("/"))))
        }
        [directory @ .., "Ext", "Form", "Module.bsl"] if is_form_directory(directory) => {
            Some((Module, format!("{}/Module", directory.join("/"))))
        }
        ["Ext", file] => {
            let name = file.strip_suffix(".bsl")?;
            is_module(&["Configuration"], name).then(|| (Module, format!("Configuration/{name}")))
        }
        [directory @ .., "Ext", file] => {
            let name = file.strip_suffix(".bsl")?;
            // Form modules live under Ext/Form. Configuration modules use
            // the tree's root Ext directory.
            if is_form_directory(directory) || directory == ["Configuration"] {
                return None;
            }
            is_module(directory, name).then(|| (Module, format!("{}/{name}", directory.join("/"))))
        }
        _ => None,
    }
}

fn metadata_collection(collection: &str) -> bool {
    !collection.eq_ignore_ascii_case("Ext")
        && classify_source_path(&format!("{collection}/Witness.xml")) == SourceKind::MetadataXml
}

fn is_subsystem_chain(segments: &[&str]) -> bool {
    segments
        .chunks(2)
        .all(|pair| matches!(pair, ["Subsystems", _]))
}

fn is_form_directory(segments: &[&str]) -> bool {
    match segments {
        ["CommonForms", _] => true,
        [collection, _, "Forms", _] => metadata_collection(collection),
        _ => false,
    }
}

fn is_template_directory(segments: &[&str]) -> bool {
    match segments {
        ["CommonTemplates", _] => true,
        [collection, _, "Templates", _] => metadata_collection(collection),
        _ => false,
    }
}

fn is_module(directory: &[&str], slot: &str) -> bool {
    match directory {
        ["Configuration"] => matches!(
            slot,
            "ManagedApplicationModule"
                | "OrdinaryApplicationModule"
                | "SessionModule"
                | "ExternalConnectionModule"
        ),
        [
            "CommonModules"
            | "CommonForms"
            | "HTTPServices"
            | "WebServices"
            | "IntegrationServices"
            | "Bots",
            _,
        ] => slot == "Module",
        ["CommonCommands", _] => slot == "CommandModule",
        [collection, _, "Commands", _] => {
            slot == "CommandModule" && metadata_collection(collection)
        }
        [collection, _, "Forms", _] => slot == "Module" && metadata_collection(collection),
        [collection, _] => {
            metadata_collection(collection)
                && matches!(
                    slot,
                    "ObjectModule" | "ManagerModule" | "RecordSetModule" | "ValueManagerModule"
                )
        }
        _ => false,
    }
}
