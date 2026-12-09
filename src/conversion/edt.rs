//! EDT is another format adapter. Profiles, reports and publication stay here.
use super::*;
use ibcmd_edt::{
    BaseReferenceXml, ConversionOptions, DirectoryConversion, Disposition,
    convert_base_reference_edt_to_xml, read_directory_project, read_directory_source,
};
use ibcmd_xml::metadata::{PackageIntent, inspect_package_intent};

/// Ephemeral private XML stage produced from an EDT project for direct
/// `infobase config import --source-format edt` or `infobase create --import`.
/// Dropping this handle deletes the private staging directory automatically.
pub(crate) struct PreparedEdtImport {
    conversion: DirectoryConversion,
    pub(crate) source_version: InfobaseConfigSourceVersion,
}

impl PreparedEdtImport {
    pub(crate) fn stage_root(&self) -> &Path {
        self.conversion.stage_root()
    }

    pub(crate) fn empty_subsystem_command_interfaces(
        &self,
    ) -> &std::collections::BTreeMap<String, ibcmd_core::identity::ObjectUuid> {
        self.conversion.empty_subsystem_command_interfaces()
    }
}

/// Ephemeral private XML stage produced from a pruned EDT main configuration
/// for extension compilation context lookup.
pub(crate) struct PreparedBaseReferenceImport {
    conversion: BaseReferenceXml,
}

impl PreparedBaseReferenceImport {
    pub(crate) fn stage_root(&self) -> &Path {
        self.conversion.stage_root()
    }
}

/// Whether a profile carries the independent coordinates of an EDT project
/// profile: an XML dialect, the MDO project format and an exact tool version.
fn is_edt_project_profile(profile: &EffectiveProfile) -> bool {
    profile.xml_dialect.is_some()
        && profile
            .constants
            .get("edt.project-format")
            .is_some_and(|entry| entry.value == "mdo")
        && profile.constants.contains_key("edt.tool-version")
}

/// Renders the EDT project profiles the registry can offer for an explicit
/// `--source-profile`, in identifier order.
fn supported_edt_profiles(profiles: &ProfileRegistry) -> String {
    let mut ids = profiles
        .profiles()
        .values()
        .filter(|profile| is_edt_project_profile(profile))
        .map(|profile| profile.id.to_string())
        .collect::<Vec<_>>();
    ids.sort();
    ids.join(", ")
}

/// Rejects an EDT project profile that declares no evidence. Such a profile
/// cannot be selected: the refusal happens before any input is read and names
/// both the profile and the missing field.
pub(crate) fn require_edt_profile_evidence(profile: &EffectiveProfile) -> Result<()> {
    if profile.evidence.is_empty() {
        bail!(
            "edt-profile-evidence-missing: профиль EDT `{}` не объявляет evidence",
            profile.id
        );
    }
    Ok(())
}

fn resolve_edt_profile(
    source_profile: &str,
) -> Result<(ConversionOptions, InfobaseConfigSourceVersion)> {
    let profiles = load_profile_registry(BUNDLED_PROFILES, None, ProfileRegistryLimits::default())
        .context("failed to load bundled conversion profiles")?;
    let profile_id = ProfileId::parse(source_profile)
        .map_err(|error| anyhow::anyhow!("некорректный профиль EDT `{source_profile}`: {error}"))?;
    let profile = profiles.get(&profile_id).ok_or_else(|| {
        anyhow::anyhow!(
            "профиль EDT `{source_profile}` не найден (поддерживаются: {})",
            supported_edt_profiles(&profiles)
        )
    })?;
    let is_edt_profile = is_edt_project_profile(profile)
        && profile.platform_build.is_none()
        && profile.storage_profile.is_none();
    if !is_edt_profile {
        bail!(
            "профиль `{source_profile}` не является профилем проекта EDT (поддерживаются: {})",
            supported_edt_profiles(&profiles)
        );
    }
    require_edt_profile_evidence(profile)?;
    let edt_version = profile
        .constants
        .get("edt.tool-version")
        .map(|entry| entry.value.clone())
        .ok_or_else(|| {
            anyhow::anyhow!("профиль EDT `{source_profile}` не задаёт edt.tool-version")
        })?;
    let runtime_version = profile
        .constants
        .get("edt.runtime-version")
        .map(|entry| entry.value.clone())
        .ok_or_else(|| {
            anyhow::anyhow!("профиль EDT `{source_profile}` не задаёт edt.runtime-version")
        })?;
    let xml_dialect = profile
        .xml_dialect
        .as_ref()
        .expect("checked above")
        .value
        .to_string();
    let source_version = match xml_dialect.as_str() {
        "2.20" => InfobaseConfigSourceVersion::V2_20,
        "2.21" => InfobaseConfigSourceVersion::V2_21,
        other => {
            bail!("версия XML-диалекта `{other}` профиля EDT `{source_profile}` не поддерживается")
        }
    };
    let options = ConversionOptions {
        edt_version,
        xml_dialect,
        runtime_version: Some(runtime_version),
    };
    Ok((options, source_version))
}

/// Validates and converts an EDT project into a private owned temporary XML
/// stage before any target infobase is opened or created.
pub(crate) fn prepare_edt_import_stage(
    source_dir: &Path,
    source_profile: &str,
) -> Result<PreparedEdtImport> {
    prepare_edt_import_stage_with_base(source_dir, source_profile, None, None)
}

pub(crate) fn prepare_edt_import_stage_with_base(
    source_dir: &Path,
    source_profile: &str,
    base_source: Option<&Path>,
    translation_proof: Option<&ibcmd_edt::DetachedFormTranslationProof>,
) -> Result<PreparedEdtImport> {
    let (options, source_version) = resolve_edt_profile(source_profile)?;
    let project = read_directory_project(source_dir)
        .with_context(|| format!("не удалось прочитать проект EDT `{}`", source_dir.display()))?;
    let conversion = match (base_source, translation_proof) {
        (Some(base_source), Some(proof)) => {
            project.edt_to_xml_with_translated_forms(&options, base_source, proof)
        }
        (Some(base_source), None) => project.edt_to_xml_with_base(&options, base_source),
        (None, _) => project.edt_to_xml(&options),
    }
    .with_context(|| {
        format!(
            "не удалось преобразовать проект EDT `{}` (профиль `{source_profile}`)",
            source_dir.display()
        )
    })?;
    validate_configuration(&conversion.canonical).map_err(|diagnostics| {
        anyhow::anyhow!(
            "каноническая проверка метаданных проекта EDT `{}` завершилась ошибкой: {diagnostics:?}",
            source_dir.display()
        )
    })?;
    Ok(PreparedEdtImport {
        conversion,
        source_version,
    })
}

/// Ordinary configuration import/create only accepts a main configuration.
/// Inspect the verified, private XML stage before opening or creating any
/// target. Other callers (notably translation) may accept extension projects.
pub(crate) fn prepare_edt_main_import_stage(
    source_dir: &Path,
    source_profile: &str,
) -> Result<PreparedEdtImport> {
    let prepared = prepare_edt_import_stage(source_dir, source_profile)?;
    let descriptor = prepared.stage_root().join("Configuration.xml");
    let bytes = fs::read(&descriptor).with_context(|| {
        format!(
            "failed to read staged EDT descriptor `{}`",
            descriptor.display()
        )
    })?;
    let document =
        XmlReader::from_slice(&bytes).context("failed to parse staged EDT descriptor")?;
    match inspect_package_intent(&document).context("failed to identify staged EDT package")? {
        Some(PackageIntent::Configuration) => Ok(prepared),
        Some(PackageIntent::Extension) => bail!(
            "EDT extension project cannot be imported as a main configuration; direct EDT extension import is not supported"
        ),
        other => {
            bail!("EDT main configuration import requires a configuration package, got {other:?}")
        }
    }
}

/// Converts a pruned EDT main configuration directly to Designer XML for
/// read-only extension compilation context lookup.
pub(crate) fn prepare_edt_base_reference_stage(
    source_dir: &Path,
    source_profile: &str,
) -> Result<PreparedBaseReferenceImport> {
    let (options, _) = resolve_edt_profile(source_profile)?;
    let conversion =
        convert_base_reference_edt_to_xml(source_dir, &options).with_context(|| {
            format!(
                "не удалось преобразовать базовый контекст EDT `{}` (профиль `{source_profile}`)",
                source_dir.display()
            )
        })?;
    let descriptor = conversion.stage_root().join("Configuration.xml");
    let bytes = fs::read(&descriptor).with_context(|| {
        format!(
            "failed to read staged EDT base descriptor `{}`",
            descriptor.display()
        )
    })?;
    let document =
        XmlReader::from_slice(&bytes).context("failed to parse staged EDT base descriptor")?;
    match inspect_package_intent(&document).context("failed to identify staged EDT base package")? {
        Some(PackageIntent::Configuration) => Ok(PreparedBaseReferenceImport { conversion }),
        Some(PackageIntent::Extension) => {
            bail!("EDT extension project cannot be used as a main configuration base reference")
        }
        other => {
            bail!("EDT base reference requires a configuration package, got {other:?}")
        }
    }
}

pub(super) fn convert(
    args: &ConvertArgs,
    profiles: &ProfileRegistry,
    source: &EffectiveProfile,
    target: &EffectiveProfile,
    mut report: ConversionReport,
) -> std::result::Result<ConversionReport, ConversionError> {
    let edt_profile = if args.source_format == ConversionFormat::Edt {
        source
    } else {
        target
    };
    let constant = |key: &str| {
        edt_profile
            .constants
            .get(key)
            .map(|value| value.value.clone())
    };
    let edt_version = constant("edt.tool-version").ok_or_else(|| {
        failure(
            &mut report,
            PHASE_DECODE,
            "conversion.edt-profile-incomplete",
            "EDT profile must declare edt.tool-version".to_owned(),
            None,
        )
    })?;
    let runtime_version = constant("edt.runtime-version").ok_or_else(|| {
        failure(
            &mut report,
            PHASE_DECODE,
            "conversion.edt-profile-incomplete",
            "EDT profile must declare an explicit edt.runtime-version".to_owned(),
            None,
        )
    })?;
    let source_dialect = source
        .xml_dialect
        .as_ref()
        .expect("coordinate checked")
        .value
        .to_string();
    let target_dialect = target
        .xml_dialect
        .as_ref()
        .expect("coordinate checked")
        .value
        .to_string();
    if source_dialect != target_dialect {
        return Err(failure(
            &mut report, PHASE_PLAN, "conversion.edt-migration-unsupported",
            "EDT conversion requires equal associated XML dialects; cross-version assets require a verified migration".to_owned(), None,
        ));
    }
    let options = ConversionOptions {
        edt_version: edt_version.clone(),
        xml_dialect: target_dialect.clone(),
        runtime_version: Some(runtime_version.clone()),
    };
    let (conversion, source_entries) = if args.source_format == ConversionFormat::Edt {
        let project = read_directory_project(&args.input).map_err(|error| {
            failure(
                &mut report,
                PHASE_DECODE,
                "conversion.edt-decode-failed",
                error.to_string(),
                Some(display_path(&args.input)),
            )
        })?;
        report.mark(PHASE_DECODE, ConversionPhaseStatus::Completed);
        if args.target_format == ConversionFormat::Edt {
            return Err(failure(
                &mut report,
                PHASE_PLAN,
                "conversion.route-unsupported",
                "EDT to EDT is not a verified route; use an explicit XML endpoint".to_owned(),
                None,
            ));
        }
        let conversion = project.edt_to_xml(&options).map_err(|error| {
            failure(
                &mut report,
                PHASE_PREFLIGHT,
                "conversion.edt-encode-preflight-failed",
                error.to_string(),
                Some(display_path(&args.input)),
            )
        })?;
        (conversion, project.file_count())
    } else {
        let tree = read_directory_source(&args.input).map_err(|error| {
            failure(
                &mut report,
                PHASE_DECODE,
                "conversion.xml-decode-failed",
                error.to_string(),
                Some(display_path(&args.input)),
            )
        })?;
        let dialects = DialectRegistry::from_profiles(profiles).map_err(|error| {
            failure(
                &mut report,
                PHASE_DECODE,
                "conversion.xml-dialect-registry-failed",
                error.to_string(),
                None,
            )
        })?;
        // The complete immutable snapshot was already validated. Load only
        // metadata envelopes for the explicit CLI profile, one file at a time.
        let mut descriptor_failure_path = None;
        tree.visit_xml_descriptors(|path, bytes| -> Result<(), String> {
            let validation = XmlReader::from_slice(bytes)
                .map_err(|error| format!("{path}: {error}"))
                .and_then(|document| {
                    validate_source_dialect(&document, &dialects, &source.id)
                        .map_err(|message| format!("{path}: {message}"))
                });
            if validation.is_err() {
                descriptor_failure_path = Some(path.to_owned());
            }
            validation
        })
        .map_err(|error| {
            failure(
                &mut report,
                PHASE_DECODE,
                "conversion.xml-source-profile-mismatch",
                error.to_string(),
                descriptor_failure_path
                    .take()
                    .or_else(|| Some(display_path(&args.input))),
            )
        })?;
        report.mark(PHASE_DECODE, ConversionPhaseStatus::Completed);
        let conversion = tree.xml_to_edt(&options).map_err(|error| {
            failure(
                &mut report,
                PHASE_PREFLIGHT,
                "conversion.edt-encode-preflight-failed",
                error.to_string(),
                Some(display_path(&args.input)),
            )
        })?;
        (conversion, tree.file_count())
    };
    validate_configuration(&conversion.canonical).map_err(|diagnostics| {
        failure(
            &mut report,
            PHASE_VALIDATE,
            "conversion.edt-canonical-invalid",
            format!("canonical metadata validation failed: {diagnostics:?}"),
            None,
        )
    })?;
    report.mark(PHASE_VALIDATE, ConversionPhaseStatus::Completed);
    report.plan = Some(ConversionPlanReport {
        kind: "format_adapter",
        route_profiles: vec![source.id.to_string(), target.id.to_string()],
        steps: vec!["codec:edt-project".to_owned()],
    });
    report.mark(PHASE_PLAN, ConversionPhaseStatus::Completed);
    report.mark(PHASE_MIGRATE, ConversionPhaseStatus::Completed);
    let retained = conversion
        .accounting
        .iter()
        .filter(|entry| matches!(entry.disposition, Disposition::Retained))
        .count();
    report.edt = Some(EdtConversionReport {
        edt_version,
        xml_dialect: target_dialect,
        runtime_version,
        canonical_objects: conversion.canonical.len(),
        canonical_retained_bytes: conversion
            .canonical
            .objects()
            .iter()
            .map(|object| object.retained_byte_len())
            .sum(),
        asset_references: conversion
            .canonical
            .objects()
            .iter()
            .map(|object| object.assets().len())
            .sum(),
        referenced_asset_bytes: conversion
            .canonical
            .objects()
            .iter()
            .flat_map(|object| object.assets())
            .map(|asset| asset.byte_len())
            .sum(),
        extensions: conversion
            .extensions
            .iter()
            .map(|extension| EdtSourceExtensionReport {
                id: extension.id,
                resources: extension.resources,
                references: extension.references,
            })
            .collect(),
        files: conversion
            .accounting
            .iter()
            .map(|entry| EdtFileAccounting {
                path: entry.path.to_string(),
                disposition: match entry.disposition {
                    Disposition::Converted => "converted",
                    Disposition::Retained => "retained",
                },
            })
            .collect(),
    });
    conversion.verify().map_err(|error| {
        failure(
            &mut report,
            PHASE_PREFLIGHT,
            "conversion.edt-target-tree-invalid",
            error.to_string(),
            None,
        )
    })?;
    ensure_destination_absent(&args.output).map_err(|message| {
        failure(
            &mut report,
            PHASE_PREFLIGHT,
            "conversion.destination-exists",
            message,
            Some(display_path(&args.output)),
        )
    })?;
    let bytes = conversion.byte_len();
    report.preflight = Some(ConversionPreflightReport {
        source_entries,
        target_entries: conversion.file_count(),
        target_bytes: bytes,
        opaque_entries: retained,
        structural_entries: 0,
    });
    report.mark(PHASE_PREFLIGHT, ConversionPhaseStatus::Completed);
    if args.dry_run {
        report.mark(PHASE_ENCODE, ConversionPhaseStatus::SkippedDryRun);
    } else {
        conversion.publish_new(&args.output).map_err(|error| {
            failure(
                &mut report,
                PHASE_ENCODE,
                "conversion.edt-publication-failed",
                error.to_string(),
                Some(display_path(&args.output)),
            )
        })?;
        report.publication = Some(ConversionPublicationReport {
            artifact: args.target_format.as_str(),
            entries: conversion.file_count(),
            bytes,
            cf_revision: None,
        });
        report.output_published = true;
        report.mark(PHASE_ENCODE, ConversionPhaseStatus::Completed);
    }
    report.ok = true;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_profile_resolves_to_independent_axes() {
        let (options, source_version) = resolve_edt_profile("edt-2026.2.2-xml-2.20").unwrap();
        assert_eq!(options.edt_version, "2026.2.2");
        assert_eq!(options.xml_dialect, "2.20");
        assert_eq!(options.runtime_version.as_deref(), Some("8.3.27"));
        assert_eq!(source_version, InfobaseConfigSourceVersion::V2_20);
    }

    #[test]
    fn legacy_profiles_still_resolve_through_the_evidence_gate() {
        let (options, source_version) = resolve_edt_profile("edt-2025.2.3-xml-2.20").unwrap();
        assert_eq!(options.edt_version, "2025.2.3");
        assert_eq!(options.xml_dialect, "2.20");
        assert_eq!(options.runtime_version.as_deref(), Some("8.3.27"));
        assert_eq!(source_version, InfobaseConfigSourceVersion::V2_20);

        let (options, source_version) = resolve_edt_profile("edt-2025.2.3-xml-2.21").unwrap();
        assert_eq!(options.edt_version, "2025.2.3");
        assert_eq!(options.xml_dialect, "2.21");
        assert_eq!(options.runtime_version.as_deref(), Some("8.5.1"));
        assert_eq!(source_version, InfobaseConfigSourceVersion::V2_21);
    }

    #[test]
    fn unknown_profile_diagnostic_lists_registry_profiles() {
        let error = resolve_edt_profile("unknown-edt-profile")
            .unwrap_err()
            .to_string();
        assert!(error.contains("edt-2025.2.3-xml-2.20"), "{error}");
        assert!(error.contains("edt-2025.2.3-xml-2.21"), "{error}");
        assert!(error.contains("edt-2026.2.2-xml-2.20"), "{error}");
    }
}
