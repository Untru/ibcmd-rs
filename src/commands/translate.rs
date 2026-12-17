//! Offline command boundary shared by source translation and the archive compiler.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use clap::{ArgGroup, Args, ValueEnum};
use ibcmd_core::artifact::ProfileId;
use ibcmd_edt::{
    TranslationResourceKind, TranslationSourceFormat, edt_project_intent, translation_resource,
};
use ibcmd_translation::{
    DictionaryLocation, DictionaryProject, Domain, InterfacePart, InterfaceSelection, Inventory,
    KeyCase, Lookup, ModelTreeInput, ModelTreeOptions, NstrOptions, NstrPlaceholderPolicy, Outcome,
    PreviewEntry, PreviewOptions, PreviewStatus, Storage, StoragePreferences, TranslationLocation,
    apply_edt_languages, apply_xml_translations, fills_empty_nstr_translations,
    is_edt_language_manifest, preview_interface, registered_languages, resolve,
    translate_model_trees, translate_nstr, validate_interface_languages,
};
use ibcmd_xml::{
    AttributeKind, XmlElement, XmlNode, XmlReader,
    metadata::{PackageIntent, inspect_package_intent},
    source_tree::{
        ReaderLimits, SourceEntry, SourceKind, SourcePath, SourceTree, SourceTreeWriter,
    },
};
use serde::{Deserialize, Serialize};

use crate::{
    cli::{CfBootstrapArgs, CfRevision},
    conversion::{TemporaryDirectory, prepare_edt_import_stage_with_base},
    legacy_version::InfobaseConfigSourceVersion,
    platform::PlatformSpec,
    profile_registry::{BUNDLED_PROFILES, ProfileRegistryLimits, load_profile_registry},
};

mod base_reference;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    Xml,
    Edt,
}

impl SourceFormat {
    pub(crate) fn engine(self) -> TranslationSourceFormat {
        match self {
            Self::Xml => TranslationSourceFormat::DesignerXml,
            Self::Edt => TranslationSourceFormat::Edt,
        }
    }

    fn root_descriptor(self) -> &'static str {
        match self {
            Self::Xml => "Configuration.xml",
            Self::Edt => "src/Configuration/Configuration.mdo",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum TranslationMode {
    Interface,
    Model,
}

impl TranslationMode {
    pub(crate) fn domain(self) -> Domain {
        match self {
            Self::Interface => Domain::Interface,
            Self::Model => Domain::Model,
        }
    }
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("translation-action").required(true).args(["dry_run", "output", "build"])))]
pub struct TranslateArgs {
    /// EDT project or hierarchical Designer XML source tree.
    #[arg(
        required_unless_present = "translation_profile",
        conflicts_with = "translation_profile"
    )]
    pub input: Option<PathBuf>,
    /// Translation profile ID from ibcmd-rs.toml.
    #[arg(long, value_name = "ID")]
    pub translation_profile: Option<String>,
    #[arg(
        long,
        value_enum,
        required_unless_present = "translation_profile",
        conflicts_with = "translation_profile"
    )]
    pub source_format: Option<SourceFormat>,
    /// Exact bundled profile, such as xml-2.21 or edt-2025.2.3-xml-2.21.
    #[arg(
        long,
        required_unless_present = "translation_profile",
        conflicts_with = "translation_profile"
    )]
    pub source_profile: Option<String>,
    #[arg(
        long,
        value_enum,
        required_unless_present = "translation_profile",
        conflicts_with = "translation_profile"
    )]
    pub mode: Option<TranslationMode>,
    #[arg(
        long,
        required_unless_present = "translation_profile",
        conflicts_with = "translation_profile"
    )]
    pub source_language: Option<String>,
    /// Repeat for multiple interface targets or to select targets from a saved profile.
    #[arg(
        long = "target-language",
        required_unless_present = "translation_profile"
    )]
    pub target_languages: Vec<String>,
    /// Select captions and/or nstr for one target. Repeat for other languages.
    #[arg(
        long = "interface-parts",
        value_name = "LANG=PART[,PART]",
        conflicts_with = "translation_profile"
    )]
    pub interface_parts: Vec<String>,
    /// Dictionary project. Repeat in lookup order, highest priority first.
    #[arg(
        long = "dictionary-project",
        required_unless_present = "translation_profile",
        conflicts_with = "translation_profile"
    )]
    pub dictionary_projects: Vec<PathBuf>,
    /// Dictionary owner name, when it differs from the source configuration name.
    #[arg(long, conflicts_with = "translation_profile")]
    pub owner: Option<String>,
    /// Base configuration source in the same format, for an extension.
    #[arg(long, conflicts_with = "translation_profile")]
    pub base: Option<PathBuf>,
    /// Dictionary owner name for inherited translations from --base.
    #[arg(long, requires = "base")]
    pub base_owner: Option<String>,
    /// Logical path prefix to translate. May be repeated.
    #[arg(long = "scope", conflicts_with = "translation_profile")]
    pub scopes: Vec<String>,
    /// Match dictionary text keys regardless of case.
    #[arg(long, conflicts_with = "translation_profile")]
    pub folded_keys: bool,
    /// Report the plan without writing files.
    #[arg(long)]
    pub dry_run: bool,
    /// Write a translated tree in the same format to this new directory.
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Build a translated .cf or .cfe directly at this new path.
    #[arg(long, requires = "platform")]
    pub build: Option<PathBuf>,
    /// Target platform when building the translated artifact.
    #[arg(long, requires = "build", value_parser = crate::platform::parse_flag)]
    pub platform: Option<PlatformSpec>,
    /// Read-only Designer XML of the main configuration for adopted CFE references.
    #[arg(long, requires = "build")]
    pub build_base_source: Option<PathBuf>,
    /// Read-only Designer XML of this extension for generated register type IDs.
    #[arg(long, requires = "build")]
    pub build_extension_source: Option<PathBuf>,
    /// Read-only original .cfe archive of this extension to preserve uncontrolled native properties of adopted objects.
    #[arg(long, alias = "build-reference-cfe", requires = "build")]
    pub build_source_cfe: Option<PathBuf>,
    /// Treat missing, empty and unsupported entries as blocking.
    #[arg(long)]
    pub strict: bool,
    /// Allow unmapped non-translatable resources (such as help, templates, and schemas without dictionary addresses) under --strict.
    #[arg(long, alias = "allow-unsupported")]
    pub allow_unmapped_resources: bool,
    /// Fill missing or empty interface translations (captions and BSL NStr) from the source language.
    #[arg(long)]
    pub fill_empty_from_source: bool,
    /// Reproduce Language Tool's interface placeholder mismatches and report their provenance.
    #[arg(long, conflicts_with = "strict")]
    pub language_tool_placeholders: bool,
    /// Write the stable JSON report to stdout, including when translation fails.
    #[arg(long)]
    pub json: bool,
}

pub(crate) struct TranslationInput {
    pub(crate) input: PathBuf,
    pub(crate) source_format: SourceFormat,
    pub(crate) source_profile: String,
    pub(crate) mode: TranslationMode,
    pub(crate) source_language: String,
    pub(crate) target_languages: Vec<String>,
    pub(crate) selection: InterfaceSelection,
    pub(crate) dictionary_projects: Vec<PathBuf>,
    pub(crate) owner: Option<String>,
    pub(crate) base: Option<PathBuf>,
    pub(crate) base_owner: Option<String>,
    pub(crate) scopes: Vec<String>,
    pub(crate) folded_keys: bool,
    pub(crate) fill_empty_from_source: bool,
}

pub(crate) fn interface_selection(
    mode: TranslationMode,
    source_language: &str,
    targets: &[String],
    rules: BTreeMap<String, Vec<InterfacePart>>,
) -> Result<InterfaceSelection> {
    if mode == TranslationMode::Model {
        ensure!(
            rules.is_empty(),
            "interface parts cannot be used in model mode"
        );
        ensure!(
            source_language.eq_ignore_ascii_case("ru")
                && matches!(targets, [target] if target.eq_ignore_ascii_case("en")),
            "model mode supports Russian to English (ru to en) with exactly one target"
        );
    }
    InterfaceSelection::new(targets, rules).map_err(anyhow::Error::msg)
}

impl TranslateArgs {
    fn resolve_input(&self) -> Result<TranslationInput> {
        if let Some(id) = &self.translation_profile {
            let settings = crate::settings::Settings::load(None)?;
            return crate::translation_preview::load_profiles(&settings)?
                .remove(id)
                .with_context(|| format!("unknown translation profile {id:?}"))?
                .into_input(&self.target_languages);
        }

        let mode = self.mode.context("translation mode is required")?;
        let source_language = self
            .source_language
            .clone()
            .context("source language is required")?;
        let mut rules = BTreeMap::new();
        for rule in &self.interface_parts {
            let (language, parts) = rule
                .split_once('=')
                .with_context(|| format!("expected LANG=PART[,PART] in {rule:?}"))?;
            let parts = parts
                .split(',')
                .map(|part| part.parse::<InterfacePart>().map_err(anyhow::Error::msg))
                .collect::<Result<Vec<_>>>()?;
            ensure!(
                rules.insert(language.to_ascii_lowercase(), parts).is_none(),
                "duplicate interface parts for language {language:?}"
            );
        }
        let selection = interface_selection(mode, &source_language, &self.target_languages, rules)?;
        Ok(TranslationInput {
            input: self
                .input
                .clone()
                .context("translation input path is required")?,
            source_format: self.source_format.context("source format is required")?,
            source_profile: self
                .source_profile
                .clone()
                .context("source profile is required")?,
            mode,
            source_language,
            target_languages: self.target_languages.clone(),
            selection,
            dictionary_projects: self.dictionary_projects.clone(),
            owner: self.owner.clone(),
            base: self.base.clone(),
            base_owner: self.base_owner.clone(),
            scopes: self.scopes.clone(),
            folded_keys: self.folded_keys,
            fill_empty_from_source: self.fill_empty_from_source,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct TranslationReport {
    pub schema_version: u32,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<TranslationMode>,
    pub strict: bool,
    pub published: Option<PathBuf>,
    pub inventory: Option<Inventory>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

impl fmt::Display for TranslationReport {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(inventory) = &self.inventory {
            write!(output, "{inventory}")?;
        }
        for warning in &self.warnings {
            writeln!(output, "Warning: {warning}")?;
        }
        for error in &self.errors {
            writeln!(output, "{error}")?;
        }
        if let Some(path) = &self.published {
            writeln!(output, "Published {}", path.display())?;
        }
        Ok(())
    }
}

pub fn run(args: &TranslateArgs) -> TranslationReport {
    let mut report = TranslationReport {
        schema_version: 1,
        ok: false,
        mode: args.mode,
        strict: args.strict,
        published: None,
        inventory: None,
        warnings: Vec::new(),
        errors: Vec::new(),
    };
    match run_workflow(args, &mut report) {
        Ok(published) => {
            report.published = published;
            report.ok = true;
        }
        Err(error) => match error.downcast_ref::<super::cf::CfCommandError>() {
            Some(build) if !build.report().errors().is_empty() => {
                report
                    .errors
                    .extend(build.report().errors().iter().map(|issue| {
                        match issue.element.as_deref() {
                            Some(element) => format!("{element}: {}", issue.message),
                            None => issue.message.clone(),
                        }
                    }));
            }
            _ => report.errors.push(format!("{error:#}")),
        },
    }
    report
}

fn run_workflow(args: &TranslateArgs, report: &mut TranslationReport) -> Result<Option<PathBuf>> {
    let input = args.resolve_input()?;
    let fill_empty_from_source = args.fill_empty_from_source || input.fill_empty_from_source;
    ensure!(
        !fill_empty_from_source || input.mode == TranslationMode::Interface,
        "--fill-empty-from-source requires interface translation"
    );
    ensure!(
        !args.language_tool_placeholders || input.mode == TranslationMode::Interface,
        "--language-tool-placeholders requires interface translation"
    );
    report.mode = Some(input.mode);
    let requested_destination = args.output.as_ref().or(args.build.as_ref());
    let publication = requested_destination
        .map(|path| {
            validate_destination(
                path,
                &input.input,
                input.base.as_deref(),
                &input.dictionary_projects,
            )
        })
        .transpose()?;
    let scope_paths = input
        .scopes
        .iter()
        .map(SourcePath::new)
        .collect::<Result<Vec<_>, _>>()?;
    let scopes = scope_paths
        .iter()
        .map(SourcePath::as_str)
        .collect::<Vec<_>>();
    let profile = SourceProfile::read(input.source_format, &input.source_profile)?;
    let tree = read_tree(input.source_format, &input.input)?;
    profile.validate(input.source_format, &tree)?;
    if input.base.is_some() && input.source_format == SourceFormat::Xml {
        ensure!(
            is_extension_source(input.source_format, &tree)?,
            "--base requires a configuration extension source"
        );
    }
    let owner = owner_name(input.source_format, &tree, input.owner.as_deref())?;
    let base = input
        .base
        .as_ref()
        .map(|path| {
            let tree = if input.mode == TranslationMode::Interface
                && input.source_format == SourceFormat::Edt
            {
                base_reference::read_edt_base_envelope(path, &tree)?
            } else {
                read_tree(input.source_format, path)?
            };
            profile.validate(input.source_format, &tree)?;
            Ok::<_, anyhow::Error>(tree)
        })
        .transpose()?;
    if input.source_format == SourceFormat::Edt {
        validate_edt_base(&tree, base.as_ref(), args.build.is_some())?;
    }
    let base_owner = base
        .as_ref()
        .map(|tree| owner_name(input.source_format, tree, input.base_owner.as_deref()))
        .transpose()?;
    let owners = [Some(owner.as_str()), base_owner.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let targets = input
        .target_languages
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let domain = input.mode.domain();
    let preferences = StoragePreferences::read(&input.input)?;
    let storages = preferences.as_ref().map_or_else(
        || default_storages(domain),
        |value| value.for_domain(domain),
    );
    let projects = input
        .dictionary_projects
        .iter()
        .map(|path| DictionaryProject::read(path, &owner))
        .collect::<Result<Vec<_>, _>>()?;
    let options = PreviewOptions {
        format: input.source_format.engine(),
        owners: &owners,
        domain,
        source_language: &input.source_language,
        target_languages: &targets,
        storages,
        key_case: if input.folded_keys
            && input.source_format == SourceFormat::Edt
            && domain == Domain::Interface
        {
            KeyCase::LanguageToolFolded
        } else if input.folded_keys {
            KeyCase::Folded
        } else if input.source_format == SourceFormat::Edt && domain == Domain::Interface {
            KeyCase::LanguageToolContext {
                case_sensitive: preferences
                    .as_ref()
                    .is_some_and(StoragePreferences::interface_context_case_sensitive),
            }
        } else {
            KeyCase::Exact
        },
        scopes: &scopes,
        placeholder_policy: if args.language_tool_placeholders {
            NstrPlaceholderPolicy::LanguageTool
        } else {
            NstrPlaceholderPolicy::Validate
        },
        fill_empty_from_source,
    };
    let (translated, localized_base) = match input.mode {
        TranslationMode::Interface => {
            let (source, base) = if input.source_format == SourceFormat::Edt {
                let source =
                    apply_edt_languages(&tree, &projects, &owner).map_err(anyhow::Error::msg)?;
                let base = base
                    .as_ref()
                    .zip(base_owner.as_deref())
                    .map(|(base_tree, base_owner)| -> Result<Cow<'_, SourceTree>> {
                        let base_with_languages =
                            apply_edt_languages(base_tree, &projects, base_owner)
                                .map_err(anyhow::Error::msg)?;
                        localize_adopted_base_form_captions(
                            &tree,
                            base_with_languages,
                            input.base.as_deref(),
                            base_owner,
                            &projects,
                            &options,
                            &input.selection,
                            input.folded_keys,
                        )
                    })
                    .transpose()?;
                (source, base)
            } else {
                (Cow::Borrowed(&tree), base.as_ref().map(Cow::Borrowed))
            };
            let inventory = preview_interface(&source, &projects, &options, &input.selection)
                .map_err(anyhow::Error::msg)?;
            check_inventory(args, report, inventory, None)?;
            validate_interface_languages(&source, base.as_deref(), &options)
                .map_err(anyhow::Error::msg)?;
            if args.dry_run {
                return Ok(None);
            }
            let translated = translate_interface(
                &source,
                base.as_deref(),
                &projects,
                &options,
                &input.selection,
            )?;
            let localized_base = base.map(Cow::into_owned);
            (translated, localized_base)
        }
        TranslationMode::Model => {
            let translated = translate_model(
                args,
                report,
                &tree,
                base_owner.as_deref().zip(base.as_ref()),
                &projects,
                &options,
            )?;
            if args.dry_run {
                return Ok(None);
            }
            (translated, None)
        }
    };
    let translated = if input.source_format == SourceFormat::Edt {
        invalidate_edt_provenance(&tree, translated)?
    } else {
        translated
    };
    let output = requested_destination.context("expected an output action")?;
    let destination = publication.context("expected a validated destination")?;
    if args.output.is_some() {
        profile.validate(input.source_format, &translated)?;
        SourceTreeWriter::publish_new(&translated, &destination)?;
        return Ok(Some(output.clone()));
    }
    let platform = args.platform.context("a build requires --platform")?;
    ensure!(
        platform.xml_version() == profile.xml,
        "build platform and source profile use different Designer XML dialects"
    );
    let stage = TemporaryDirectory::new("translation")?;
    let staged_source = stage.path().join("source");
    let translated = if input.source_format == SourceFormat::Edt
        && input.mode == TranslationMode::Interface
        && translated
            .entries()
            .iter()
            .any(|file| is_edt_language_manifest(file.path().as_str()))
    {
        // The compiler consumes the registered Language objects. The copied
        // .tlx resources are inputs to the translation step only.
        SourceTree::new(
            translated
                .entries()
                .iter()
                .filter(|file| !is_edt_language_manifest(file.path().as_str()))
                .cloned()
                .collect(),
        )?
    } else {
        translated
    };
    SourceTreeWriter::publish_new(&translated, &staged_source)?;
    let edt_base_path = input
        .base
        .as_deref()
        .filter(|_| input.source_format == SourceFormat::Edt && args.build_base_source.is_none());
    if let Some(path) = edt_base_path {
        crate::extension::base_context::require_separate_destination(path, &destination)?;
    }
    let (edt_base, base_error) = match edt_base_path
        .map(|path| {
            base_reference::prepare_from_edt_dir(
                path,
                &translated,
                stage.path(),
                &input.source_profile,
                localized_base.as_ref(),
            )
            .with_context(|| {
                format!(
                    "prepare compiler context from EDT project {}",
                    path.display()
                )
            })
        })
        .transpose()
    {
        Ok(stage) => (stage, None),
        // A base can be a language-only project when the CFE carries all the
        // references needed by the compiler. Keep that route available.
        Err(error) => (None, Some(error)),
    };
    let build_base_source = args
        .build_base_source
        .clone()
        .or_else(|| edt_base.as_ref().map(|base| base.stage_root().to_owned()));
    let translation_proof = edt_base
        .as_ref()
        .zip(base.as_ref())
        .filter(|_| input.mode == TranslationMode::Interface)
        .map(|(_, base)| {
            ibcmd_edt::DetachedFormTranslationProof::from_authored_sources(
                &tree,
                base,
                &translated,
                &input.target_languages,
            )
        });
    let edt = if input.source_format == SourceFormat::Edt {
        Some(prepare_edt_import_stage_with_base(
            &staged_source,
            &input.source_profile,
            build_base_source.as_deref(),
            translation_proof.as_ref(),
        )?)
    } else {
        None
    };
    let build = super::cf::run_bootstrap(
        CfBootstrapArgs {
            source_limits: Default::default(),
            source_dir: staged_source,
            output: destination,
            platform: Some(platform),
            source_version: profile.xml,
            base_source: build_base_source,
            extension_source: args.build_extension_source.clone(),
            source_cfe: args.build_source_cfe.clone(),
            target_profile: String::new(),
            profile_dir: None,
            revision: CfRevision::Format16,
            storage_version: 5,
            page_size: None,
            reserved: 0,
            base_free: true,
        },
        edt.as_ref(),
    );
    if let Some(error) = base_error {
        if build.is_ok() {
            report
                .warnings
                .push(format!("CFE built without XML base context: {error:#}"));
        } else {
            report.errors.push(format!("{error:#}"));
        }
    }
    if let super::cf::CfCommandReport::Bootstrap(bootstrap) = build? {
        for warning in bootstrap.warnings {
            report.warnings.push(warning.message);
        }
    }
    Ok(Some(output.clone()))
}

fn invalidate_edt_provenance(original: &SourceTree, translated: SourceTree) -> Result<SourceTree> {
    // The converter only restores a snapshot when the active EDT files still
    // match it. A translated copy must use the typed conversion path.
    let is_provenance =
        |entry: &SourceEntry| entry.path().as_str().starts_with(".ibcmd-provenance/");
    if !translated.entries().iter().any(is_provenance) || &translated == original {
        return Ok(translated);
    }
    Ok(SourceTree::new(
        translated
            .entries()
            .iter()
            .filter(|entry| !is_provenance(entry))
            .cloned()
            .collect(),
    )?)
}

fn check_inventory(
    args: &TranslateArgs,
    report: &mut TranslationReport,
    inventory: Inventory,
    writable_owner: Option<&str>,
) -> Result<()> {
    let publication_blocker = inventory
        .entries
        .iter()
        .find(|entry| entry.status == PreviewStatus::PublicationBlocked)
        .and_then(|entry| entry.detail.clone());
    let blocked = inventory
        .entries
        .iter()
        .filter(|entry| {
            if writable_owner.is_some_and(|owner| owner != entry.location.owner) {
                return false;
            }
            if args.allow_unmapped_resources && is_unmapped_resource(entry) {
                return false;
            }
            args.strict
                && matches!(
                    entry.status,
                    PreviewStatus::Missing
                        | PreviewStatus::MissingSource
                        | PreviewStatus::Cleared
                        | PreviewStatus::Empty
                        | PreviewStatus::Unsupported
                )
                || (!args.dry_run || args.strict)
                    && matches!(
                        entry.status,
                        PreviewStatus::Conflict
                            | PreviewStatus::ReadError
                            | PreviewStatus::InvalidTranslation,
                    )
        })
        .count();
    report.inventory = Some(inventory);
    if let Some(detail) = publication_blocker {
        bail!("{detail}");
    }
    ensure!(
        blocked == 0,
        "translation blocked by {blocked} report entries"
    );
    Ok(())
}

fn is_unmapped_resource(entry: &PreviewEntry) -> bool {
    entry.status == PreviewStatus::Unsupported
        && entry.location.key.is_none()
        && entry.target_language.is_none()
        && entry
            .detail
            .as_deref()
            .is_some_and(|detail| detail.ends_with("has no dictionary address"))
}

fn translate_model(
    args: &TranslateArgs,
    report: &mut TranslationReport,
    tree: &SourceTree,
    base: Option<(&str, &SourceTree)>,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
) -> Result<SourceTree> {
    let (inventory, trees) = plan_model(tree, base, projects, options)?;
    check_inventory(args, report, inventory, Some(options.owners[0]))?;
    trees
        .into_iter()
        .next()
        .context("model translation produced no source tree")
}

pub(crate) fn plan_model(
    tree: &SourceTree,
    base: Option<(&str, &SourceTree)>,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
) -> Result<(Inventory, Vec<SourceTree>)> {
    let owner = options.owners[0];
    let mut inputs = vec![ModelTreeInput {
        owner,
        base_owner: base.map(|(owner, _)| owner),
        format: options.format,
        source: tree,
    }];
    if let Some((owner, tree)) = base {
        inputs.push(ModelTreeInput {
            owner,
            base_owner: None,
            format: options.format,
            source: tree,
        });
    }
    let result = translate_model_trees(
        &inputs,
        projects,
        &ModelTreeOptions {
            storages: options.storages,
            key_case: options.key_case,
        },
    )
    .map_err(anyhow::Error::msg)?;
    let mut inventory = Inventory {
        entries: Vec::new(),
        interface_parts: None,
    };
    for change in result.changes {
        let resource = model_resource(options.format, &change.owner, &change.source_path)?;
        if !in_scope(&resource, options.scopes) {
            continue;
        }
        let base = [change.owner.as_str()];
        let owners = if change.owner == owner {
            options.owners
        } else {
            &base
        };
        let source_name = change.source.rsplit('.').next().unwrap_or(&change.source);
        let selected = resolve(
            projects,
            &Lookup {
                domain: Domain::Model,
                language: "en",
                owners,
                storages: options.storages,
                key_case: options.key_case,
                context: Some((&resource, &change.dictionary_key)),
                source: source_name,
            },
        );
        let dictionary = match selected {
            Outcome::Translated(entry) => vec![DictionaryLocation::from(entry)],
            _ => Vec::new(),
        };
        inventory.entries.push(PreviewEntry {
            location: TranslationLocation {
                owner: change.owner,
                resource,
                key: Some(change.dictionary_key),
                source_path: change.source_path.to_string(),
                line: change.line,
            },
            target_language: Some("en".to_owned()),
            source: Some(change.source),
            previous: None,
            value: Some(change.target),
            status: PreviewStatus::Translated,
            dictionary,
            detail: None,
        });
    }
    for diagnostic in result.diagnostics {
        let resource = model_resource(options.format, &diagnostic.owner, &diagnostic.source_path)?;
        if !in_scope(&resource, options.scopes) {
            continue;
        }
        inventory.entries.push(PreviewEntry {
            location: TranslationLocation {
                owner: diagnostic.owner,
                resource,
                key: diagnostic.dictionary_key,
                source_path: diagnostic.source_path.to_string(),
                line: diagnostic.line,
            },
            target_language: Some("en".to_owned()),
            source: None,
            previous: None,
            value: None,
            status: match diagnostic.message.as_str() {
                "model dictionary entry missing" => PreviewStatus::Missing,
                "empty model dictionary entry" => PreviewStatus::Empty,
                _ => PreviewStatus::Unsupported,
            },
            dictionary: Vec::new(),
            detail: Some(diagnostic.message),
        });
    }
    let translated = result
        .trees
        .first()
        .context("model translation produced no source tree")?;
    let mut blocker = if let Some((owner, base)) = base {
        let translated_base = result
            .trees
            .get(1)
            .context("model translation produced no base tree")?;
        if base == translated_base {
            None
        } else {
            let path = base
                .entries()
                .iter()
                .find(|entry| !contains_model_entry(translated_base, entry))
                .or_else(|| {
                    translated_base
                        .entries()
                        .iter()
                        .find(|entry| !contains_model_entry(base, entry))
                })
                .context("model translation produced an unidentifiable base tree change")?
                .path();
            Some((
                owner,
                model_resource(options.format, owner, path)?,
                path,
                "model translation needs to modify --base, which is read-only".to_owned(),
            ))
        }
    } else {
        None
    };
    if blocker.is_none() && !options.scopes.is_empty() {
        let root = match options.format {
            TranslationSourceFormat::DesignerXml => SourceFormat::Xml.root_descriptor(),
            TranslationSourceFormat::Edt => SourceFormat::Edt.root_descriptor(),
        };
        for entry in tree.entries() {
            let path = entry.path();
            if path.as_str() == root || contains_model_entry(translated, entry) {
                continue;
            }
            let resource = model_resource(options.format, owner, path)?;
            if !in_scope(&resource, options.scopes) {
                blocker = Some((
                    owner,
                    resource,
                    path,
                    format!("model translation needs to modify {path} outside --scope"),
                ));
                break;
            }
        }
    }
    if let Some((owner, resource, path, detail)) = blocker {
        inventory.entries.push(PreviewEntry {
            location: TranslationLocation {
                owner: owner.to_owned(),
                resource,
                key: None,
                source_path: path.to_string(),
                line: None,
            },
            target_language: Some("en".to_owned()),
            source: None,
            previous: None,
            value: None,
            status: PreviewStatus::PublicationBlocked,
            dictionary: Vec::new(),
            detail: Some(detail),
        });
    }
    inventory.entries.sort_by(|a, b| {
        let a = &a.location;
        let b = &b.location;
        (&a.owner, &a.resource, &a.source_path, a.line, &a.key).cmp(&(
            &b.owner,
            &b.resource,
            &b.source_path,
            b.line,
            &b.key,
        ))
    });
    Ok((inventory, result.trees))
}

fn contains_model_entry(tree: &SourceTree, entry: &SourceEntry) -> bool {
    tree.entries()
        .binary_search_by(|candidate| candidate.path().cmp(entry.path()))
        .ok()
        .is_some_and(|index| tree.entries()[index] == *entry)
}

fn model_resource(
    format: TranslationSourceFormat,
    owner: &str,
    path: &ibcmd_xml::source_tree::SourcePath,
) -> Result<String> {
    Ok(translation_resource(format, owner, path)?.map_or_else(
        || path.to_string(),
        |resource| resource.dictionary_path.to_string(),
    ))
}

fn in_scope(resource: &str, scopes: &[&str]) -> bool {
    scopes.is_empty()
        || scopes.iter().any(|scope| {
            resource == *scope
                || resource
                    .strip_prefix(scope)
                    .is_some_and(|suffix| suffix.starts_with('/'))
        })
}

/// Localizes captions of the owning base configuration's adopted forms in
/// memory when `--base` and a matching `base_owner` dictionary are supplied.
///
/// Only forms paired with a `BaseForm/Form.form` snapshot in the extension are
/// translated (detached forms stay untouched so authored-layout proof matches
/// the original base form). This removes the need to pre-translate and rewrite
/// the entire main EDT configuration to disk before translating an extension.
#[allow(clippy::too_many_arguments)]
fn localize_adopted_base_form_captions<'a>(
    extension: &SourceTree,
    base: Cow<'a, SourceTree>,
    base_dir: Option<&Path>,
    base_owner: &str,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
    selection: &InterfaceSelection,
    folded_keys: bool,
) -> Result<Cow<'a, SourceTree>> {
    if !projects.iter().any(|project| project.owner() == base_owner) {
        return Ok(base);
    }
    let captions = selection.targets_for(options.target_languages, InterfacePart::Captions);
    if captions.is_empty() {
        return Ok(base);
    }
    let base_registered =
        registered_languages(&base, TranslationSourceFormat::Edt).map_err(anyhow::Error::msg)?;
    let base_targets: Vec<&str> = captions
        .into_iter()
        .filter(|code| base_registered.contains_key(&code.to_ascii_lowercase()))
        .collect();
    if base_targets.is_empty() {
        return Ok(base);
    }
    let base_entries: BTreeSet<&str> = base
        .entries()
        .iter()
        .map(|entry| entry.path().as_str())
        .collect();
    let mut scope_strings = Vec::new();
    for entry in extension.entries() {
        let Some(stem) = entry.path().as_str().strip_suffix("/BaseForm/Form.form") else {
            continue;
        };
        let Some(relative) = stem.strip_prefix("src/") else {
            continue;
        };
        let base_form_path = format!("{stem}/Form.form");
        if !base_entries.contains(base_form_path.as_str()) {
            continue;
        }
        let scope = format!("{relative}/Form");
        if in_scope(&scope, options.scopes) {
            scope_strings.push(scope);
        }
    }
    if scope_strings.is_empty() {
        return Ok(base);
    }
    let base_preferences = base_dir
        .map(StoragePreferences::read)
        .transpose()?
        .flatten();
    let base_storages = base_preferences.as_ref().map_or_else(
        || default_storages(Domain::Interface),
        |value| value.for_domain(Domain::Interface),
    );
    let base_owners = [base_owner];
    let base_scopes: Vec<&str> = scope_strings.iter().map(String::as_str).collect();
    let base_options = PreviewOptions {
        format: TranslationSourceFormat::Edt,
        owners: &base_owners,
        domain: Domain::Interface,
        source_language: options.source_language,
        target_languages: &base_targets,
        storages: base_storages,
        key_case: if folded_keys {
            KeyCase::LanguageToolFolded
        } else {
            KeyCase::LanguageToolContext {
                case_sensitive: base_preferences
                    .as_ref()
                    .is_some_and(StoragePreferences::interface_context_case_sensitive),
            }
        },
        scopes: &base_scopes,
        placeholder_policy: options.placeholder_policy,
        fill_empty_from_source: options.fill_empty_from_source,
    };
    let translated =
        apply_xml_translations(&base, None, projects, &base_options).map_err(anyhow::Error::msg)?;
    Ok(Cow::Owned(translated.tree))
}

fn translate_interface(
    tree: &SourceTree,
    base: Option<&SourceTree>,
    projects: &[DictionaryProject],
    options: &PreviewOptions<'_>,
    selection: &InterfaceSelection,
) -> Result<SourceTree> {
    let captions = selection.targets_for(options.target_languages, InterfacePart::Captions);
    let nstr = selection.targets_for(options.target_languages, InterfacePart::Nstr);
    let tree = if captions.is_empty() {
        Cow::Borrowed(tree)
    } else {
        let options = PreviewOptions {
            target_languages: &captions,
            ..*options
        };
        Cow::Owned(
            apply_xml_translations(tree, base, projects, &options)
                .map_err(anyhow::Error::msg)?
                .tree,
        )
    };
    if nstr.is_empty() {
        return Ok(tree.into_owned());
    }
    let fill_from_source = options.fill_empty_from_source
        || fills_empty_nstr_translations(&tree, options.format, options.storages)
            .map_err(anyhow::Error::msg)?;
    let mut entries = Vec::with_capacity(tree.entries().len());
    for entry in tree.entries() {
        if entry.kind() != SourceKind::Module {
            entries.push(entry.clone());
            continue;
        }
        let resource = translation_resource(options.format, options.owners[0], entry.path())?;
        let Some(resource) =
            resource.filter(|resource| resource.kind == TranslationResourceKind::Module)
        else {
            entries.push(entry.clone());
            continue;
        };
        let path = resource.dictionary_path.as_str();
        if !in_scope(path, options.scopes) {
            entries.push(entry.clone());
            continue;
        }
        let source = std::str::from_utf8(entry.bytes())?;
        let translated = translate_nstr(
            source,
            projects,
            &NstrOptions {
                resource: path,
                owners: options.owners,
                source_language: options.source_language,
                target_languages: &nstr,
                storages: options.storages,
                key_case: options.key_case,
                placeholder_policy: options.placeholder_policy,
                fill_from_source,
            },
        )
        .with_context(|| format!("module {}", entry.path()))?;
        if translated.text == source {
            entries.push(entry.clone());
        } else {
            entries.push(SourceEntry::from_bytes(
                entry.path().clone(),
                translated.text.into_bytes(),
            )?);
        }
    }
    Ok(SourceTree::new(entries)?)
}

pub(crate) fn default_storages(domain: Domain) -> &'static [Storage] {
    match domain {
        Domain::Interface => &[Storage::Context, Storage::Common],
        Domain::Model => &[
            Storage::Context,
            Storage::Common,
            Storage::CamelCase,
            Storage::LegacyCommon,
        ],
    }
}

pub(crate) fn read_tree(format: SourceFormat, path: &Path) -> Result<SourceTree> {
    let limits = ReaderLimits::default();
    match format {
        SourceFormat::Xml => Ok(ibcmd_edt::read_xml_source(path, limits)?),
        SourceFormat::Edt => Ok(ibcmd_edt::read_project(path, limits)?.tree().clone()),
    }
}

fn entry<'a>(tree: &'a SourceTree, path: &str) -> Result<&'a SourceEntry> {
    tree.entries()
        .iter()
        .find(|entry| entry.path().as_str() == path)
        .with_context(|| format!("missing source descriptor {path}"))
}

fn child<'a>(element: &'a XmlElement, local: &str) -> Option<&'a XmlElement> {
    element.children().iter().find_map(|node| match node {
        XmlNode::Element(child) if child.name().local() == local => Some(child),
        _ => None,
    })
}

pub(crate) fn owner_name(
    format: SourceFormat,
    tree: &SourceTree,
    supplied: Option<&str>,
) -> Result<String> {
    if let Some(name) = supplied {
        ensure!(!name.trim().is_empty(), "dictionary owner must be nonempty");
        return Ok(name.to_owned());
    }
    if format == SourceFormat::Edt
        && let Some(name) = edt_project_intent(tree)?.project_name
    {
        return Ok(name);
    }
    let document = XmlReader::from_slice(entry(tree, format.root_descriptor())?.bytes())?;
    let root = document.root();
    let name = match format {
        SourceFormat::Xml => child(root, "Configuration")
            .and_then(|node| child(node, "Properties"))
            .and_then(|node| child(node, "Name")),
        SourceFormat::Edt => child(root, "name"),
    }
    .context("missing configuration name; supply --owner")?;
    let name = element_text(name);
    ensure!(
        !name.trim().is_empty(),
        "configuration name is empty; supply --owner"
    );
    Ok(name)
}

fn element_text(element: &XmlElement) -> String {
    element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Text(value) => Some(value.value()),
            _ => None,
        })
        .collect::<String>()
}

pub(crate) fn is_extension_source(format: SourceFormat, tree: &SourceTree) -> Result<bool> {
    match format {
        SourceFormat::Xml => {
            let document = XmlReader::from_slice(entry(tree, format.root_descriptor())?.bytes())?;
            Ok(inspect_package_intent(&document)? == Some(PackageIntent::Extension))
        }
        SourceFormat::Edt => {
            let project = edt_project_intent(tree)?;
            Ok(project.extension || project.extension_purpose)
        }
    }
}

// Check the explicit tree before resolving inherited dictionary values. The
// Eclipse identity is a comparison key and never determines which files to open.
pub(crate) fn validate_edt_base(
    tree: &SourceTree,
    base: Option<&SourceTree>,
    building: bool,
) -> Result<()> {
    let project = edt_project_intent(tree)?;
    if let Some(base) = base {
        ensure!(
            project.extension || project.extension_purpose,
            "--base requires a configuration extension source"
        );
        let supplied = edt_project_intent(base)?;
        ensure!(
            !supplied.extension,
            "--base must be a main EDT configuration"
        );
        if let Some(binding) = project.base_project {
            ensure!(
                supplied.project_name.as_deref() == Some(binding),
                "--base does not match EDT Base-Project `{binding}`"
            );
        }
    } else {
        ensure!(
            !building || project.base_project.is_none(),
            "EDT archive build requires --base for the declared Base-Project"
        );
    }
    Ok(())
}

pub(crate) struct SourceProfile {
    xml: InfobaseConfigSourceVersion,
    runtime: Option<String>,
}

impl SourceProfile {
    pub(crate) fn read(format: SourceFormat, name: &str) -> Result<Self> {
        let profiles =
            load_profile_registry(BUNDLED_PROFILES, None, ProfileRegistryLimits::default())?;
        let id = ProfileId::parse(name)
            .map_err(|error| anyhow::anyhow!("invalid profile {name}: {error}"))?;
        let profile = profiles
            .get(&id)
            .with_context(|| format!("unknown profile {name}"))?;
        let edt = profile
            .constants
            .get("edt.project-format")
            .is_some_and(|entry| entry.value == "mdo");
        ensure!(
            edt == (format == SourceFormat::Edt)
                && profile.platform_build.is_none()
                && profile.storage_profile.is_none(),
            "profile {name} has the wrong source format"
        );
        let dialect = &profile
            .xml_dialect
            .as_ref()
            .context("source profile has no Designer XML dialect")?
            .value;
        let xml = match dialect.to_string().as_str() {
            "2.20" => InfobaseConfigSourceVersion::V2_20,
            "2.21" => InfobaseConfigSourceVersion::V2_21,
            _ => bail!("unsupported Designer XML dialect {dialect}"),
        };
        let runtime = if edt {
            Some(
                profile
                    .constants
                    .get("edt.runtime-version")
                    .context("EDT runtime profile is missing")?
                    .value
                    .clone(),
            )
        } else {
            None
        };
        Ok(Self { xml, runtime })
    }

    pub(crate) fn validate(&self, format: SourceFormat, tree: &SourceTree) -> Result<()> {
        let descriptor = entry(tree, format.root_descriptor())?;
        let document = XmlReader::from_slice(descriptor.bytes())?;
        match format {
            SourceFormat::Xml => {
                let root = document.root();
                ensure!(
                    root.name().local() == "MetaDataObject"
                        && child(root, "Configuration").is_some(),
                    "expected a Designer configuration descriptor"
                );
                let version = root.attributes().iter().find(|attr| matches!(attr.kind(), AttributeKind::Ordinary(name) if name.prefix().is_none() && name.local() == "version"));
                ensure!(
                    version.is_some_and(|attr| attr.value() == self.xml.as_str()),
                    "Configuration.xml does not use the declared XML-{} profile",
                    self.xml.as_str()
                );
            }
            SourceFormat::Edt => {
                ensure!(
                    document.root().name().local() == "Configuration",
                    "expected an EDT configuration descriptor"
                );
                let manifest = std::str::from_utf8(entry(tree, "DT-INF/PROJECT.PMF")?.bytes())?;
                let mut runtime = manifest
                    .lines()
                    .filter_map(|line| line.strip_prefix("Runtime-Version:"))
                    .map(str::trim);
                ensure!(
                    runtime.next() == self.runtime.as_deref() && runtime.next().is_none(),
                    "PROJECT.PMF Runtime-Version disagrees with the declared EDT profile"
                );
            }
        }
        Ok(())
    }
}

fn validate_destination(
    destination: &Path,
    input: &Path,
    base: Option<&Path>,
    dictionaries: &[PathBuf],
) -> Result<PathBuf> {
    let name = destination
        .file_name()
        .context("destination has no file name")?;
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let parent = fs::canonicalize(parent)
        .with_context(|| format!("could not resolve destination parent: {}", parent.display()))?;
    let resolved = parent.join(name);
    match fs::symlink_metadata(&resolved) {
        Ok(_) => bail!("destination already exists: {}", destination.display()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
    }
    for protected in std::iter::once(input)
        .chain(base)
        .chain(dictionaries.iter().map(PathBuf::as_path))
    {
        let protected = fs::canonicalize(protected).with_context(|| {
            format!(
                "could not resolve translation root: {}",
                protected.display()
            )
        })?;
        ensure!(
            !resolved.starts_with(&protected) && !protected.starts_with(&resolved),
            "destination must be separate from the source and dictionary roots: {}",
            destination.display()
        );
    }
    Ok(resolved)
}
