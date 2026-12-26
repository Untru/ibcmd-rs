//! EDT is another format adapter. Profiles, reports and publication stay here.
use super::*;
use ibcmd_edt::{
    BaseReferenceXml, ConversionOptions, DirectoryConversion, Disposition,
    convert_base_reference_edt_to_xml, read_directory_project, read_directory_source,
};
use ibcmd_format_schema::edt::{
    EDT_PROJECT_FORMAT_CONSTANT, EDT_RUNTIME_VERSION_CONSTANT, EDT_TOOL_VERSION_CONSTANT,
    EdtProfileAxes, EdtProfileAxesError, EdtToolVersion,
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

/// One rejection of a profile's typed EDT axes, carrying the stable diagnostic
/// code and message the caller reports.
#[derive(Debug)]
pub(crate) struct EdtAxesDiagnostic {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

fn witnessed_versions() -> String {
    EdtToolVersion::WITNESSED
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn axes_diagnostic(profile: &EffectiveProfile, error: EdtProfileAxesError) -> EdtAxesDiagnostic {
    let id = profile.id.as_str();
    match error {
        EdtProfileAxesError::MissingProjectFormat => EdtAxesDiagnostic {
            code: "edt-profile-project-format-missing",
            message: format!("профиль EDT `{id}` не задаёт {EDT_PROJECT_FORMAT_CONSTANT}"),
        },
        EdtProfileAxesError::UnsupportedProjectFormat(value) => EdtAxesDiagnostic {
            code: "edt-profile-project-format-unsupported",
            message: format!(
                "профиль EDT `{id}` задаёт неподдерживаемый {EDT_PROJECT_FORMAT_CONSTANT} `{value}`: ожидается `mdo`"
            ),
        },
        EdtProfileAxesError::MissingToolVersion => EdtAxesDiagnostic {
            code: "edt-profile-tool-version-missing",
            message: format!("профиль EDT `{id}` не задаёт {EDT_TOOL_VERSION_CONSTANT}"),
        },
        EdtProfileAxesError::InvalidToolVersion(value) => EdtAxesDiagnostic {
            code: "edt-profile-tool-version-invalid",
            message: format!(
                "профиль EDT `{id}` задаёт недопустимый {EDT_TOOL_VERSION_CONSTANT} `{value}`: ожидается линейка N.N или точная версия N.N.N / N.N.N+B без ведущих нулей"
            ),
        },
        EdtProfileAxesError::MissingRuntimeVersion => EdtAxesDiagnostic {
            code: "edt-profile-runtime-version-missing",
            message: format!("профиль EDT `{id}` не задаёт {EDT_RUNTIME_VERSION_CONSTANT}"),
        },
        EdtProfileAxesError::InvalidRuntimeVersion(value) => EdtAxesDiagnostic {
            code: "edt-profile-runtime-version-invalid",
            message: format!(
                "профиль EDT `{id}` задаёт недопустимый {EDT_RUNTIME_VERSION_CONSTANT} `{value}`: ожидается N.N.N или N.N.N.N без ведущих нулей"
            ),
        },
    }
}

/// Parses a profile's typed EDT axes (`edt.project-format`, `edt.tool-version`,
/// `edt.runtime-version`) and requires the tool version to be witnessed.
///
/// This is the one validation used for bundled profiles and for external
/// `--profile-dir` profiles, so a profile that cannot describe a supported EDT
/// endpoint is refused before any input is read.
pub(crate) fn require_edt_profile_axes(
    profile: &EffectiveProfile,
) -> std::result::Result<EdtProfileAxes, EdtAxesDiagnostic> {
    let axes = EdtProfileAxes::from_constants(
        profile
            .constants
            .iter()
            .map(|(key, entry)| (key.as_str(), entry.value.as_str())),
    )
    .map_err(|error| axes_diagnostic(profile, error))?;
    if !axes.tool_version.is_witnessed() {
        return Err(EdtAxesDiagnostic {
            code: "edt-tool-version-not-witnessed",
            message: format!(
                "профиль EDT `{}` объявляет {EDT_TOOL_VERSION_CONSTANT} `{}`, но это поколение не подтверждено evidence; подтверждены: {}",
                profile.id,
                axes.tool_version,
                witnessed_versions()
            ),
        });
    }
    Ok(axes)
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
    let is_edt_profile = profile.xml_dialect.is_some()
        && profile.platform_build.is_none()
        && profile.storage_profile.is_none();
    if !is_edt_profile {
        bail!(
            "профиль `{source_profile}` не является профилем проекта EDT (поддерживаются: {})",
            supported_edt_profiles(&profiles)
        );
    }
    require_edt_profile_evidence(profile)?;
    let axes = require_edt_profile_axes(profile)
        .map_err(|diagnostic| anyhow::anyhow!("{}: {}", diagnostic.code, diagnostic.message))?;
    let edt_version = axes.tool_version.to_string();
    let runtime_version = axes.runtime_version;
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
    use crate::profile_registry::BUNDLED_PROFILES;
    use ibcmd_core::artifact::ProfileId;
    use ibcmd_core::profile::{
        ProfileRegistry, ProfileSourceKind, parse_profile_source, resolve_profiles,
    };

    #[test]
    fn invalid_form_controls_stop_edt_publication() -> Result<()> {
        use crate::conversion::convert as convert_source;
        use ibcmd_edt::read_xml_source;

        const BUTTON: &str = "CovBoundButtonCheck_true";
        for (build, xml, edt) in [
            ("8.3.27.2214", "xml-2.20", "edt-2025.2-xml-2.20"),
            ("8.5.1.1150", "xml-2.21", "edt-2025.2.3-xml-2.21"),
            ("8.5.1.1529", "xml-2.21", "edt-2025.2.3-xml-2.21"),
        ] {
            let native = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/1c-fixtures/coverage")
                .join(build)
                .join("combined/native");
            let root = fs::read_to_string(native.join("Configuration.xml"))?;
            let (_, tail) = root.split_once("<ChildObjects>").unwrap();
            let (children, _) = tail.split_once("</ChildObjects>").unwrap();
            let mut cases = vec![
                (BUTTON, "Check", "UnexpectedCheck", "UnexpectedCheck"),
                (
                    BUTTON,
                    "<Check>true</Check>",
                    "<Check>InvalidBool</Check>",
                    "InvalidBool",
                ),
            ];
            if build == "8.5.1.1529" {
                cases.extend([
                    (
                        "CovCheckBoxFieldHorizontalStretch_true",
                        "HorizontalStretch",
                        "UnexpectedStretch",
                        "UnexpectedStretch",
                    ),
                    (
                        "CovModernInputFieldWidthInCard",
                        ">Full</WidthInCard>",
                        ">UnknownWidth</WidthInCard>",
                        "UnknownWidth",
                    ),
                ]);
            }
            for (form, original, invalid, expected) in cases {
                let dir = crate::test_scratch::TestScratch::new("edt-invalid-form");
                let input = dir.join("xml");
                fs::create_dir_all(input.join("Languages"))?;
                let body = format!("CommonForms/{form}/Ext/Form.xml");
                fs::create_dir_all(input.join(&body).parent().unwrap())?;
                for path in [
                    "Languages/English.xml",
                    "Languages/Русский.xml",
                    &format!("CommonForms/{form}.xml"),
                    &body,
                ] {
                    fs::copy(native.join(path), input.join(path))?;
                }
                let entry = format!("<CommonForm>{form}</CommonForm>");
                let roster: String = children
                    .split_inclusive('\n')
                    .filter(|line| {
                        line.trim().is_empty()
                            || line.contains("<Language>")
                            || line.trim() == entry
                    })
                    .collect();
                let configuration = root.replacen(children, &roster, 1);
                fs::write(input.join("Configuration.xml"), configuration)?;
                let mut args = ConvertArgs {
                    input,
                    output: dir.join("project"),
                    source_format: ConversionFormat::Xml,
                    target_format: ConversionFormat::Edt,
                    source_profile: xml.into(),
                    target_profile: edt.into(),
                    loss: ConversionLossPolicy::Error,
                    dry_run: false,
                    report: None,
                    profile_dir: None,
                    source_compression: CfCompression::RawDeflate,
                    target_revision: CfRevision::Format16,
                    target_storage_version: 5,
                    target_page_size: None,
                    target_reserved: 0,
                    max_source_bytes: None,
                    max_asset_bytes: None,
                    max_cf_payload_bytes: None,
                };
                let snapshot = || read_xml_source(&args.input, ReaderLimits::default());
                if form == BUTTON && original == "Check" {
                    let before = snapshot()?;
                    assert!(convert_source(&args)?.output_published);
                    assert!(
                        args.output
                            .join(format!("src/CommonForms/{form}/Form.form"))
                            .is_file()
                    );
                    assert!(snapshot()? == before, "{build} {form}: modified source");
                    args.output = dir.join("rejected");
                }
                let path = args.input.join(body);
                let source = fs::read_to_string(&path)?;
                let changed = source.replace(original, invalid);
                assert!(source != changed, "{build} {form}: missing {original}");
                fs::write(path, changed)?;
                let before = snapshot()?;
                let error = convert_source(&args).unwrap_err();
                let report = error.report();
                let [diagnostic] = report.errors.as_slice() else {
                    panic!("{build} {form} unexpected diagnostics {:?}", report.errors);
                };
                assert_eq!(diagnostic.phase, PHASE_PREFLIGHT);
                assert_eq!(diagnostic.code, "conversion.edt-encode-preflight-failed");
                assert!(
                    diagnostic.message.contains(expected),
                    "{build} {form} {error}"
                );
                assert!(!report.output_published && report.publication.is_none());
                assert!(!args.output.try_exists()?);
                assert!(
                    snapshot()? == before,
                    "{build} {form}: modified source on failure"
                );
            }
        }
        Ok(())
    }

    /// Resolves the bundled registry with one additional external profile,
    /// exactly as `--profile-dir` adds it.
    fn registry_with_external_profile(json: &str) -> ProfileRegistry {
        let mut documents = BUNDLED_PROFILES
            .iter()
            .map(|profile| {
                parse_profile_source(profile.name, ProfileSourceKind::Bundled, profile.json)
                    .expect("bundled profile parses")
            })
            .collect::<Vec<_>>();
        documents.push(
            parse_profile_source("external/test.json", ProfileSourceKind::External, json)
                .expect("external profile parses"),
        );
        resolve_profiles(documents).expect("profile registry resolves")
    }

    /// Parses the EDT axes of an external profile declared with `constants`.
    fn external_axes(
        id: &str,
        constants: &str,
    ) -> std::result::Result<EdtProfileAxes, EdtAxesDiagnostic> {
        let json = format!(
            r#"{{"schema_version":1,"id":"{id}","status":"experimental","xml_dialect":"2.20","constants":{constants},"evidence":["external/test.json"]}}"#
        );
        let registry = registry_with_external_profile(&json);
        let profile = registry
            .get(&ProfileId::parse(id).expect("profile id parses"))
            .expect("external profile is in the registry");
        require_edt_profile_axes(profile)
    }

    #[test]
    fn series_and_legacy_profiles_resolve_to_independent_axes_and_round_trip_xml() {
        let fixture = |relative: &str| {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
            ibcmd_edt::read_xml_source(path, ReaderLimits::default()).unwrap()
        };
        let xml_220 = fixture("tests/fixtures/file-infobase/empty-xml-8.3.27");
        let xml_221 = fixture("crates/ibcmd-edt/tests/fixtures/subsystem-ci/src");

        for (profile_id, expected_edt, expected_xml, expected_runtime, expected_source) in [
            (
                "edt-2025.1-xml-2.20",
                "2025.1",
                "2.20",
                "8.3.27",
                InfobaseConfigSourceVersion::V2_20,
            ),
            (
                "edt-2025.2-xml-2.20",
                "2025.2",
                "2.20",
                "8.3.27",
                InfobaseConfigSourceVersion::V2_20,
            ),
            (
                "edt-2025.2-xml-2.21",
                "2025.2",
                "2.21",
                "8.5.1",
                InfobaseConfigSourceVersion::V2_21,
            ),
            (
                "edt-2026.1-xml-2.20",
                "2026.1",
                "2.20",
                "8.3.27",
                InfobaseConfigSourceVersion::V2_20,
            ),
            (
                "edt-2026.1-xml-2.21",
                "2026.1",
                "2.21",
                "8.5.1",
                InfobaseConfigSourceVersion::V2_21,
            ),
            (
                "edt-2026.2-xml-2.20",
                "2026.2",
                "2.20",
                "8.3.27",
                InfobaseConfigSourceVersion::V2_20,
            ),
            (
                "edt-2026.2-xml-2.21",
                "2026.2",
                "2.21",
                "8.5.1",
                InfobaseConfigSourceVersion::V2_21,
            ),
            (
                "edt-2026.2.2-xml-2.20",
                "2026.2.2",
                "2.20",
                "8.3.27",
                InfobaseConfigSourceVersion::V2_20,
            ),
        ] {
            let (options, source_version) = resolve_edt_profile(profile_id).unwrap();
            assert_eq!(options.edt_version, expected_edt, "{profile_id}");
            assert_eq!(options.xml_dialect, expected_xml, "{profile_id}");
            assert_eq!(
                options.runtime_version.as_deref(),
                Some(expected_runtime),
                "{profile_id}"
            );
            assert_eq!(source_version, expected_source, "{profile_id}");

            let source = match expected_xml {
                "2.20" => &xml_220,
                "2.21" => &xml_221,
                _ => panic!("missing XML fixture for {profile_id}"),
            };
            let project = ibcmd_edt::xml_to_edt(source, &options)
                .and_then(|converted| ibcmd_edt::Project::from_tree(converted.tree))
                .unwrap_or_else(|error| panic!("{profile_id}: {error}"));
            let returned = ibcmd_edt::edt_to_xml(&project, &options)
                .unwrap_or_else(|error| panic!("{profile_id}: {error}"));
            assert_eq!(&returned.tree, source, "{profile_id}");
        }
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
        for profile_id in [
            "edt-2025.1-xml-2.20",
            "edt-2025.2-xml-2.20",
            "edt-2025.2-xml-2.21",
            "edt-2025.2.3-xml-2.20",
            "edt-2025.2.3-xml-2.21",
            "edt-2026.1-xml-2.20",
            "edt-2026.1-xml-2.21",
            "edt-2026.2-xml-2.20",
            "edt-2026.2-xml-2.21",
            "edt-2026.2.2-xml-2.20",
        ] {
            assert!(
                error.contains(profile_id),
                "{profile_id} missing in {error}"
            );
        }
    }

    #[test]
    fn external_witnessed_profile_parses_its_typed_axes() {
        let axes = external_axes(
            "edt-external-witnessed-2-20",
            r#"{"edt.project-format":"mdo","edt.tool-version":"2025.2.3+30","edt.runtime-version":"8.3.27"}"#,
        )
        .expect("witnessed external profile is accepted");
        assert_eq!(axes.tool_version.to_string(), "2025.2.3+30");
        assert_eq!(axes.runtime_version, "8.3.27");
        assert_eq!(axes.project_format.to_string(), "mdo");
        assert!(axes.tool_version.is_witnessed());
    }

    #[test]
    fn external_unwitnessed_edt_tool_version_is_refused_with_a_stable_code() {
        let diagnostic = external_axes(
            "edt-external-unwitnessed-2-20",
            r#"{"edt.project-format":"mdo","edt.tool-version":"2026.9.1","edt.runtime-version":"8.3.27"}"#,
        )
        .unwrap_err();
        assert_eq!(diagnostic.code, "edt-tool-version-not-witnessed");
        assert!(
            diagnostic.message.contains("2026.9.1"),
            "{}",
            diagnostic.message
        );
        for series in ["2025.1", "2025.2", "2026.1", "2026.2"] {
            assert!(
                diagnostic.message.contains(series),
                "{series} missing in {}",
                diagnostic.message
            );
        }
    }

    #[test]
    fn external_bad_edt_axes_are_refused_before_any_input_is_read() {
        for (index, (constants, expected_code)) in [
            (
                r#"{"edt.project-format":"mdo","edt.tool-version":"latest","edt.runtime-version":"8.3.27"}"#,
                "edt-profile-tool-version-invalid",
            ),
            (
                r#"{"edt.project-format":"mdo","edt.tool-version":"2026.2.2","edt.runtime-version":"8.3"}"#,
                "edt-profile-runtime-version-invalid",
            ),
            (
                r#"{"edt.project-format":"xml","edt.tool-version":"2026.2.2","edt.runtime-version":"8.3.27"}"#,
                "edt-profile-project-format-unsupported",
            ),
            (
                r#"{"edt.tool-version":"2026.2.2","edt.runtime-version":"8.3.27"}"#,
                "edt-profile-project-format-missing",
            ),
            (
                r#"{"edt.project-format":"mdo","edt.runtime-version":"8.3.27"}"#,
                "edt-profile-tool-version-missing",
            ),
            (
                r#"{"edt.project-format":"mdo","edt.tool-version":"2026.2.2"}"#,
                "edt-profile-runtime-version-missing",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("edt-external-axis-{index}");
            let diagnostic = external_axes(&id, constants).unwrap_err();
            assert_eq!(diagnostic.code, expected_code, "{constants}");
            assert!(
                diagnostic.message.contains(&id),
                "{constants}: {}",
                diagnostic.message
            );
        }
    }
}
