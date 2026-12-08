use crate::{DictionaryError, Domain, Storage, dictionary_text, properties, read_text};
use ibcmd_edt::TranslationSourceFormat;
use ibcmd_xml::source_tree::SourceTree;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

/// The explicit read order in a translating project's Language Tool settings.
/// Interface and model lookups filter the shared list to their own domain.
pub struct StoragePreferences {
    interface: Vec<Storage>,
    model: Vec<Storage>,
    interface_context_case_sensitive: bool,
}

#[derive(Deserialize)]
struct SettingsFile {
    read: Option<Vec<String>>,
    context: Option<HashMap<String, ContextStorageFile>>,
}

#[derive(Deserialize)]
struct ContextStorageFile {
    settings: Option<HashMap<String, String>>,
}

pub(crate) fn fills_empty_interface_translations(tree: &SourceTree) -> Result<bool, String> {
    const PREFS: &str = ".settings/com.e1c.langtool.v8.dt.prefs";
    const FILL_FROM_SOURCE: &str = "translationProperties/fillEmptyInterfaceTranslationFromSource";
    let Ok(index) = tree
        .entries()
        .binary_search_by(|entry| entry.path().as_str().cmp(PREFS))
    else {
        return Ok(false);
    };
    let path = Path::new(PREFS);
    let text =
        dictionary_text(path, tree.entries()[index].bytes()).map_err(|err| err.to_string())?;
    let values = properties::parse(path, &text, false).map_err(|err| err.to_string())?;
    Ok(values
        .iter()
        .rfind(|property| property.key == FILL_FROM_SOURCE)
        .is_some_and(|property| property.value.trim().eq_ignore_ascii_case("true")))
}

/// Whether this EDT interface project fills missing NStr variants from source.
pub fn fills_empty_nstr_translations(
    tree: &SourceTree,
    format: TranslationSourceFormat,
    storages: &[Storage],
) -> Result<bool, String> {
    if format != TranslationSourceFormat::Edt || !storages.contains(&Storage::Context) {
        return Ok(false);
    }
    fills_empty_interface_translations(tree)
}

impl StoragePreferences {
    /// Read an explicitly configured storage order. A missing settings file
    /// or read field leaves the caller's profile in control of lookup order.
    pub fn read(project_root: &Path) -> Result<Option<Self>, DictionaryError> {
        let settings = project_root.join(ibcmd_edt::TRANSLATION_STORAGES_PATH);
        match fs::symlink_metadata(&settings) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(DictionaryError::file(&settings, err.to_string())),
            Ok(metadata) if !metadata.is_file() || metadata.is_symlink() => {
                return Err(DictionaryError::file(
                    &settings,
                    "expected a regular settings file",
                ));
            }
            Ok(_) => (),
        }
        Self::parse(&settings, &read_text(&settings)?)
    }

    pub fn from_bytes(path: &Path, bytes: &[u8]) -> Result<Option<Self>, DictionaryError> {
        Self::parse(path, &dictionary_text(path, bytes)?)
    }

    fn parse(settings: &Path, text: &str) -> Result<Option<Self>, DictionaryError> {
        let config: Option<SettingsFile> = yaml_serde::from_str(text)
            .map_err(|err| DictionaryError::file(settings, err.to_string()))?;
        let Some(SettingsFile {
            read: Some(read),
            context,
        }) = config
        else {
            return Ok(None);
        };
        let mut preferences = Self {
            interface: Vec::new(),
            model: Vec::new(),
            interface_context_case_sensitive: context
                .as_ref()
                .and_then(|context| context.get("interface"))
                .and_then(|interface| interface.settings.as_ref())
                .and_then(|settings| settings.get("key_case_sensitve"))
                .is_some_and(|value| value.eq_ignore_ascii_case("true")),
        };
        for id in read {
            let (storage, order) = match id.as_str() {
                "context:interface" => (Storage::Context, &mut preferences.interface),
                "context:model" => (Storage::Context, &mut preferences.model),
                "dictionary:common-interface" => (Storage::Common, &mut preferences.interface),
                "dictionary:common" => (Storage::Common, &mut preferences.model),
                "dictionary:common-camelcase" => (Storage::CamelCase, &mut preferences.model),
                "dictionary:common-legacy" => (Storage::LegacyCommon, &mut preferences.model),
                _ => {
                    return Err(DictionaryError::file(
                        settings,
                        format!("unsupported storage id {id}"),
                    ));
                }
            };
            if order.contains(&storage) {
                return Err(DictionaryError::file(
                    settings,
                    format!("duplicate storage id {id}"),
                ));
            }
            order.push(storage);
        }
        Ok(Some(preferences))
    }

    pub fn for_domain(&self, domain: Domain) -> &[Storage] {
        match domain {
            Domain::Interface => &self.interface,
            Domain::Model => &self.model,
        }
    }

    pub fn interface_context_case_sensitive(&self) -> bool {
        self.interface_context_case_sensitive
    }
}
