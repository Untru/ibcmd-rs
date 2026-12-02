//! Read-only translation profiles shared by the editor and MCP hosts.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use ibcmd_translation::{
    DictionaryProject, Inventory, KeyCase, PreviewOptions, StoragePreferences, preview,
    validate_interface_languages,
};
use ibcmd_xml::source_tree::{SourcePath, SourceTree};
use serde::{Deserialize, Serialize};

use crate::commands::translate::{
    SourceFormat, SourceProfile, TranslationMode, default_storages, is_extension_source,
    owner_name, plan_model, read_tree, validate_edt_base,
};

#[cfg(unix)]
pub(crate) const STORAGE_SETTINGS: &str = ".settings/translation_storages.yml";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Profile {
    pub id: String,
    pub source_root: PathBuf,
    source_format: SourceFormat,
    source_profile: String,
    source_language: String,
    target_languages: Vec<String>,
    pub dictionary_projects: Vec<PathBuf>,
    owner: Option<String>,
    pub base_root: Option<PathBuf>,
    base_owner: Option<String>,
    #[serde(default)]
    folded_keys: bool,
    #[serde(default)]
    scopes: Vec<String>,
    #[serde(default = "interface_mode")]
    mode: TranslationMode,
}

fn interface_mode() -> TranslationMode {
    TranslationMode::Interface
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Choice<'a> {
    id: &'a str,
    source_root: &'a Path,
    target_languages: &'a [String],
    mode: TranslationMode,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DirectoryPreview<'a> {
    inventory: Inventory,
    source_roots: BTreeMap<String, &'a Path>,
}

#[derive(Deserialize)]
struct Configured {
    #[serde(default)]
    translation: Vec<Profile>,
}

pub(crate) fn profiles(text: &str, settings: &Path) -> Result<BTreeMap<String, Profile>> {
    let document: Configured = toml::from_str(text.trim_start_matches('\u{feff}'))?;
    let parent = settings.parent().context("settings path needs a parent")?;
    let mut result = BTreeMap::new();
    for mut profile in document.translation {
        ensure!(
            !profile.id.trim().is_empty(),
            "translation profile has an empty id"
        );
        ensure!(
            !profile.dictionary_projects.is_empty() && !profile.target_languages.is_empty(),
            "translation profile {} needs a dictionary and target language",
            profile.id
        );
        if profile.mode == TranslationMode::Model {
            ensure!(
                profile.source_language.eq_ignore_ascii_case("ru")
                    && profile.target_languages.len() == 1
                    && profile.target_languages[0].eq_ignore_ascii_case("en"),
                "model profile {} requires Russian to English (ru to en)",
                profile.id
            );
        }
        SourceProfile::read(profile.source_format, &profile.source_profile)?;
        ensure!(
            profile.base_owner.is_none() || profile.base_root.is_some(),
            "translation profile {} requires base-root with base-owner",
            profile.id
        );
        for scope in &mut profile.scopes {
            *scope = SourcePath::new(scope.as_str())?.as_str().to_owned();
        }
        profile.source_root = parent.join(profile.source_root);
        profile.base_root = profile.base_root.map(|root| parent.join(root));
        for project in &mut profile.dictionary_projects {
            *project = parent.join(&project);
        }
        let id = profile.id.clone();
        ensure!(
            result.insert(id.clone(), profile).is_none(),
            "duplicate translation profile {id}"
        );
    }
    Ok(result)
}

pub(crate) fn load_profiles(
    settings: &crate::settings::Settings,
) -> Result<BTreeMap<String, Profile>> {
    let mut result = BTreeMap::new();
    for file in settings.files() {
        let path = &file.path;
        result.extend(
            profiles(&fs::read_to_string(path)?, path)
                .with_context(|| format!("translation profiles in {}", path.display()))?,
        );
    }
    Ok(result)
}

impl Profile {
    pub(crate) fn validate_base_source(&self, tree: &SourceTree) -> Result<()> {
        ensure!(
            self.base_root.is_none() || is_extension_source(self.source_format, tree)?,
            "a translation profile can use base-root only for a configuration extension"
        );
        Ok(())
    }

    pub(crate) fn choice(&self) -> Choice<'_> {
        Choice {
            id: &self.id,
            source_root: &self.source_root,
            target_languages: &self.target_languages,
            mode: self.mode,
        }
    }

    pub(crate) fn target(&self, requested: &str) -> Result<&str> {
        self.target_languages
            .iter()
            .find(|language| language.eq_ignore_ascii_case(requested))
            .map(String::as_str)
            .context("target language is not configured for this translation profile")
    }

    pub(crate) fn owners(
        &self,
        tree: &SourceTree,
        base: Option<&SourceTree>,
    ) -> Result<(String, Option<String>)> {
        let profile = SourceProfile::read(self.source_format, &self.source_profile)?;
        profile.validate(self.source_format, tree)?;
        if let Some(base) = base {
            profile.validate(self.source_format, base)?;
        }
        if self.source_format == SourceFormat::Edt {
            validate_edt_base(tree, base, false)?;
        }
        let owner = owner_name(self.source_format, tree, self.owner.as_deref())?;
        let base_owner = base
            .map(|tree| owner_name(self.source_format, tree, self.base_owner.as_deref()))
            .transpose()?;
        Ok((owner, base_owner))
    }

    pub(crate) fn preview_tree(
        &self,
        tree: &SourceTree,
        owner: &str,
        base: Option<(&str, &SourceTree)>,
        projects: &[DictionaryProject],
        target: &str,
        preferences: Option<&StoragePreferences>,
    ) -> Result<Inventory> {
        let target = self.target(target)?;
        let domain = self.mode.domain();
        let owners = [Some(owner), base.map(|(owner, _)| owner)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let scopes = self.scopes.iter().map(String::as_str).collect::<Vec<_>>();
        let options = PreviewOptions {
            format: self.source_format.engine(),
            owners: &owners,
            domain,
            source_language: &self.source_language,
            target_languages: &[target],
            storages: preferences.map_or_else(
                || default_storages(domain),
                |value| value.for_domain(domain),
            ),
            key_case: if self.folded_keys {
                KeyCase::Folded
            } else {
                KeyCase::Exact
            },
            scopes: &scopes,
        };
        match self.mode {
            TranslationMode::Interface => {
                let inventory = preview(tree, projects, &options).map_err(anyhow::Error::msg)?;
                validate_interface_languages(tree, base.map(|(_, tree)| tree), &options)
                    .map_err(anyhow::Error::msg)?;
                Ok(inventory)
            }
            TranslationMode::Model => {
                plan_model(tree, base, projects, &options).map(|(inventory, _)| inventory)
            }
        }
    }

    pub(crate) fn preview_directory(&self, target: &str) -> Result<DirectoryPreview<'_>> {
        self.target(target)?;
        let tree = read_tree(self.source_format, &self.source_root)?;
        self.validate_base_source(&tree)?;
        let base = self
            .base_root
            .as_ref()
            .map(|root| read_tree(self.source_format, root))
            .transpose()?;
        let (owner, base_owner) = self.owners(&tree, base.as_ref())?;
        let dictionaries = self
            .dictionary_projects
            .iter()
            .map(|path| DictionaryProject::read(path, &owner))
            .collect::<Result<Vec<_>, _>>()?;
        let preferences = StoragePreferences::read(&self.source_root)?;
        let inventory = self.preview_tree(
            &tree,
            &owner,
            base_owner.as_deref().zip(base.as_ref()),
            &dictionaries,
            target,
            preferences.as_ref(),
        )?;
        let mut source_roots = BTreeMap::new();
        if let Some((base_owner, base_root)) = base_owner.zip(self.base_root.as_deref()) {
            source_roots.insert(base_owner, base_root);
        }
        source_roots.insert(owner, self.source_root.as_path());
        Ok(DirectoryPreview {
            inventory,
            source_roots,
        })
    }
}
