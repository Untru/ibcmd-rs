//! Native spelling of verified, standalone ordinary XML to CF/CFE compilation.
use super::{
    IMPORT, OutputReport,
    extension_first_install::{compile_tree, verify_authored_identity},
    extension_output::{SourceTree, seal_tree, with_private_payload},
    extension_save::{SaveCustody, absent},
    parse::ImportOutRequest,
    protected_report::{ProtectedReport, require_disjoint, require_scratch_outside},
};
use crate::{
    compiler::artifact::{PackageIntent, discover_source_package, validate_output_intent},
    legacy_version::InfobaseConfigSourceVersion as Version,
    metadata_model::xml::{Element, MetadataXml},
    mssql::{base_free_cf::target_entries, strict_import_content_equal},
    mssql_dump::{
        config_save::{write_rows_cf_guarded_with_policy, write_rows_cfe_with_policy},
        export_verified_ordinary_cf_entries_to_source,
    },
};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use ibcmd_cf::bootstrap::BootstrapPublicationCustody;
use ibcmd_core::storage::StorageBuildError;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    path::{Path, PathBuf},
};

#[derive(Serialize)]
struct ImportOutReport {
    output: PathBuf,
    source_version: String,
    source_files: usize,
    identical_files: usize,
    elements: usize,
    bytes_written: u64,
    cleanup_warning: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
}

/// Keep the source preimage check separate from output ownership checks:
/// a source change must refuse publication but still clean an owned temp.
struct BoundSourceOutput<'a> {
    output: SaveCustody,
    source: &'a SourceTree,
    destination: &'a Path,
    request: &'a ImportOutRequest,
    report: &'a OutputReport,
}

impl BootstrapPublicationCustody for BoundSourceOutput<'_> {
    fn check_parent(&self) -> Result<(), StorageBuildError> {
        self.output.check_parent()
    }
    fn bind_temporary(&mut self, path: &Path, file: &File) -> Result<(), StorageBuildError> {
        self.output.bind_temporary(path, file)
    }
    fn check_temporary(&self, path: &Path, file: Option<&File>) -> Result<(), StorageBuildError> {
        self.output.check_temporary(path, file)
    }
    fn check_published(&self, path: &Path) -> Result<(), StorageBuildError> {
        self.output.check_published(path)
    }
    fn before_publish(&self) -> Result<(), StorageBuildError> {
        let verify = || -> Result<()> {
            self.source.verify()?;
            require_disjoint(&self.source.root, &self.request.output)?;
            require_disjoint(&self.source.root, self.destination)?;
            for context in [&self.request.common.db_path, &self.request.common.data]
                .into_iter()
                .flatten()
            {
                require_disjoint(context, &self.request.output)?;
                require_disjoint(context, self.destination)?;
            }
            if let OutputReport::Protected(report) = self.report {
                report.verify()?;
            }
            Ok(())
        };
        verify().map_err(|error| {
            StorageBuildError::Interrupted(format!("source preimage changed: {error:#}"))
        })
    }
}

fn source_root(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    crate::infobase::export_commands::validate_unlinked_path(&path)?;
    let metadata = fs::symlink_metadata(&path)?;
    if metadata.is_file() {
        ensure!(
            path.file_name()
                .is_some_and(|name| name == "Configuration.xml"),
            "ordinary CF import requires a complete Configuration.xml source"
        );
        Ok(path
            .parent()
            .context("configuration source parent absent")?
            .to_owned())
    } else {
        ensure!(
            metadata.is_dir(),
            "ordinary CF import requires a source directory"
        );
        Ok(path)
    }
}

pub(super) fn require_ordinary_environment() -> Result<()> {
    // These switches are laboratory substitutions or intentionally incomplete
    // output routes. The verified route always compiles its own bound source.
    for variable in [
        "IBCMD_RS_BASE_FREE_ENTRIES_FROM",
        "IBCMD_RS_BASE_FREE_KEEP_OURS",
        "IBCMD_RS_BASE_FREE_ENTRIES_ONLY",
        "IBCMD_RS_BASE_FREE_ALLOW_FAILURES",
        "IBCMD_RS_BASE_ROWS_DIR",
        "IBCMD_RS_ROW_OVERRIDE_DIR",
        "IBCMD_RS_FORM_BODY_OVERRIDE_DIR",
        "IBCMD_RS_PROFILE_NATIVE_INVENTORY",
    ] {
        ensure!(
            std::env::var_os(variable).is_none(),
            "ordinary CF output cannot use the research override {variable}"
        );
    }
    Ok(())
}

fn compare_complete_tree(
    source: &SourceTree,
    copy: &Path,
    rendered: &Path,
    paths: &std::collections::BTreeSet<PathBuf>,
) -> Result<(usize, usize, Vec<String>)> {
    let inventory = Path::new("ConfigDumpInfo.xml");
    let mut expected = source.witness.file_digests();
    expected.remove(inventory);
    let mut actual = seal_tree(rendered, Some(paths), true)?.file_digests();
    ensure!(
        actual.remove(inventory).is_some(),
        "compiled CF omitted its dump inventory"
    );
    compare_source_files(copy, rendered, expected, actual, "CF")
}

fn compare_source_files(
    copy: &Path,
    rendered: &Path,
    expected: BTreeMap<PathBuf, (u64, [u8; 32])>,
    actual: BTreeMap<PathBuf, (u64, [u8; 32])>,
    kind: &str,
) -> Result<(usize, usize, Vec<String>)> {
    ensure!(
        actual.keys().eq(expected.keys()),
        "compiled {kind} source paths differ from the complete input"
    );
    let mut identical = 0;
    let mut warnings = Vec::new();
    for (path, expected_digest) in &expected {
        crate::cancel::check()?;
        if actual.get(path) == Some(expected_digest) {
            identical += 1;
            continue;
        }
        let relative = path.to_str().context("non-UTF8 source path")?;
        let rendered_bytes = fs::read(rendered.join(path))?;
        let source_bytes = fs::read(copy.join(path))?;
        let digest = |bytes: &[u8]| (bytes.len() as u64, <[u8; 32]>::from(Sha256::digest(bytes)));
        ensure!(
            digest(&source_bytes) == *expected_digest
                && actual.get(path) == Some(&digest(&rendered_bytes)),
            "source comparison bytes changed: {relative}"
        );
        let mut warning = None;
        let generated = if path.ends_with("Ext/Form.xml") {
            let checked = |file: &Path| {
                let bytes = fs::read(copy.join(file)).ok()?;
                (expected.get(file)? == &digest(&bytes)).then_some(bytes)
            };
            let config = || checked(Path::new("Configuration.xml"));
            match kind {
                "CF" => {
                    ibcmd_xml::source_defaults::project_generated_table_bars(&source_bytes, config)
                }
                "CFE" => {
                    let own = path
                        .parent()
                        .and_then(Path::parent)
                        .and_then(|owner| checked(&owner.with_extension("xml")))
                        .and_then(|bytes| {
                            crate::extension::build::form_descriptor_adopted(&bytes).ok()
                        })
                        == Some(false);
                    if own {
                        ibcmd_xml::source_defaults::project_extension_table_bars(
                            &source_bytes,
                            config,
                        )
                    } else {
                        None
                    }
                }
                _ => None,
            }
        } else {
            None
        };
        let source_bytes = generated.unwrap_or(source_bytes);
        let same = if kind == "CFE"
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        {
            // Ordinary CF import's measured form/default normalizations are
            // not evidence for an extension. Keep the strict structural
            // XML comparison, but do not infer its ordinary-only rewrites.
            ibcmd_xml::equal_ignoring_source_formatting(&rendered_bytes, &source_bytes)
                || crate::extension::build::projected_handlers_match(
                    copy,
                    &relative.replace('\\', "/"),
                    &source_bytes,
                    |xml| ibcmd_xml::equal_ignoring_source_formatting(&rendered_bytes, xml),
                    &mut warnings,
                )
                || (path.ends_with("Ext/Template.xml")
                    && ibcmd_xml::source_defaults::spreadsheet_font_scale_equal(
                        &source_bytes,
                        &rendered_bytes,
                    ))
        } else {
            strict_import_content_equal(relative, &rendered_bytes, &source_bytes, &mut warning)
                || (kind == "CF"
                    && relative == "Configuration.xml"
                    && ibcmd_xml::metadata::matches_configuration_reader_edition(
                        &source_bytes,
                        &rendered_bytes,
                    ))
        };
        ensure!(same, "compiled {kind} differs at {relative}");
        warnings.extend(warning);
    }
    Ok((expected.len(), identical, warnings))
}

fn is_cfe_output(path: &Path) -> bool {
    path.extension()
        .and_then(|suffix| suffix.to_str())
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case("cfe"))
}

fn require_local_extension_source(source: &SourceTree, copy: &Path) -> Result<()> {
    // The Configuration and language adoption descriptors occur in the
    // self-contained native empty and own-module fixtures. No other
    // adopted object or inherited property state is inferred without a
    // separately supplied main-configuration context.
    fn check(
        node: &Element,
        intrinsic: Option<&Element>,
        language: bool,
        root_info: Option<&Element>,
        empty_root_interfaces: bool,
    ) -> Result<()> {
        for child in &node.children {
            let allowed = intrinsic.is_some_and(|properties| std::ptr::eq(properties, node));
            match child.name.as_str() {
                "ObjectBelonging" => ensure!(
                    allowed && child.text == "Adopted",
                    "standalone CFE source requires a main-configuration context for adopted metadata"
                ),
                "ExtendedConfigurationObject" => ensure!(
                    allowed
                        && language
                        && uuid::Uuid::parse_str(&child.text).is_ok_and(|id| !id.is_nil()),
                    "standalone CFE source requires a main-configuration context for adopted identity"
                ),
                "PropertyState" => ensure!(
                    // Both retained native empty extensions explicitly
                    // author these root header flags with no interface body.
                    // A nonempty or other inherited property remains contextual.
                    empty_root_interfaces
                        && root_info.is_some_and(|info| std::ptr::eq(info, node))
                        && child.children.len() == 2
                        && child.child_text("State") == Some("Extended")
                        && matches!(
                            child.child_text("Property"),
                            Some("CommandInterface" | "MainSectionCommandInterface")
                        ),
                    "standalone CFE source requires a main-configuration context for inherited property state"
                ),
                _ => {}
            }
            check(child, intrinsic, language, root_info, empty_root_interfaces)?;
        }
        Ok(())
    }

    let files = source.witness.file_digests();
    let empty_root_interfaces = !files.keys().any(|path| {
        matches!(
            path.to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase()
                .as_str(),
            "ext/commandinterface.xml" | "ext/mainsectioncommandinterface.xml"
        )
    });
    for relative in files.keys() {
        crate::cancel::check()?;
        let path = relative
            .to_str()
            .context("non-UTF8 extension source path")?;
        if !crate::metadata_model::audit::is_descriptor_xml(path) {
            continue;
        }
        let xml = MetadataXml::parse(&fs::read(copy.join(relative))?)?;
        ensure!(
            xml.root.name == "MetaDataObject",
            "invalid extension descriptor root at {path}"
        );
        let object = xml.object()?;
        let root = relative == Path::new("Configuration.xml") && object.name == "Configuration";
        let language = relative.starts_with("Languages")
            && relative.components().count() == 2
            && object.name == "Language";
        check(
            object,
            (root || language)
                .then(|| object.child("Properties"))
                .flatten(),
            language,
            root.then(|| object.child("InternalInfo")).flatten(),
            empty_root_interfaces,
        )
        .with_context(|| format!("extension source descriptor {}", relative.display()))?;
    }
    Ok(())
}

fn build_cfe(
    request: &ImportOutRequest,
    source: &SourceTree,
    report: &OutputReport,
) -> Result<ImportOutReport> {
    require_ordinary_environment()?;
    for variable in [
        "IBCMD_RS_CFE_BUILD_KEEP",
        "IBCMD_RS_LOAD_NO_VERIFY",
        "IBCMD_RS_LEGACY_EXPORT",
        "IBCMD_RS_MODEL_EXPORT",
        "IBCMD_RS_MODEL_EXPORT_SHADOW",
        "IBCMD_RS_XML_2_21_FORM_PASS",
        "IBCMD_RS_EXTENSION_MODE",
        "IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT",
        "IBCMD_RS_PROFILE_INDEXES_ONLY",
    ] {
        ensure!(
            std::env::var_os(variable).is_none(),
            "standalone CFE output cannot use research override {variable}"
        );
    }
    let output = std::path::absolute(&request.output)?;
    let custody = SaveCustody::new(output.parent().context("missing CFE output parent")?)?;
    let destination = custody
        .canonical_parent
        .join(output.file_name().context("missing CFE output filename")?);
    require_disjoint(&source.root, &destination)?;
    absent(&destination)?;
    let _engine = ibcmd_cancel::engine();
    let (rows, version, files, identical, warnings) =
        with_private_payload(request.common.temp.as_deref(), |scratch| {
            let copy = scratch.join("source");
            source.copy(&copy)?;
            let package = discover_source_package(&copy)?;
            ensure!(
                package.intent == PackageIntent::Extension
                    && package.root_xml == copy.join("Configuration.xml"),
                "standalone CFE output requires an authored extension Configuration.xml"
            );
            validate_output_intent(package.intent, &destination)?;
            let xml = MetadataXml::parse(&fs::read(&package.root_xml)?)?;
            let version = match xml.version() {
                Some("2.20") => Version::V2_20,
                Some("2.21") => Version::V2_21,
                _ => anyhow::bail!("unclassified CFE source XML dialect"),
            };
            let requested = match request.common.platform {
                Some(platform) => {
                    ensure!(
                        matches!(platform.display(), "8.3.27.2214" | "8.5.1.1529"),
                        "standalone CFE output requires an evidenced exact platform profile"
                    );
                    crate::platform::note_export_platform(platform);
                    Some(platform.xml_version())
                }
                None => request.common.source_version,
            };
            ensure!(
                requested.is_none_or(|v| v == version),
                "requested platform XML dialect differs from the CFE source"
            );
            require_local_extension_source(source, &copy)?;
            let archive = compile_tree(&copy, None, version, scratch)?;
            verify_authored_identity(&copy, &archive)?;
            // The compiler validates and re-renders its graph. Independently
            // compare the admitted manifest and complete authored path census,
            // using the original source witness rather than projected defaults.
            let rendered = scratch.join("rendered");
            let reader = crate::extension::export_entries_with_base_to_source(
                "storage:cfe-bootstrap",
                archive
                    .rows
                    .iter()
                    .map(|(name, bytes)| (name.clone(), bytes.clone()))
                    .collect(),
                &rendered,
                false,
                version,
                None,
            )?;
            let entries = &reader.storage;
            let names = entries
                .entries
                .iter()
                .map(|row| row.logical_name.as_str())
                .collect::<BTreeSet<_>>();
            ensure!(
                entries.failed == 0
                    && entries.opaque == 0
                    && entries.supported == archive.rows.len()
                    && entries.logical_entries == archive.rows.len()
                    && entries.physical_entries == archive.rows.len()
                    && entries.entries.len() == archive.rows.len()
                    && names
                        .iter()
                        .copied()
                        .eq(archive.rows.keys().map(String::as_str)),
                "compiled CFE readback did not account for its exact manifest graph"
            );
            let witness = seal_tree(&rendered, None, true)?;
            witness.require_complete_source_paths()?;
            let mut expected = source.witness.file_digests();
            expected.remove(Path::new("ConfigDumpInfo.xml"));
            let actual = witness.file_digests();
            ensure!(
                !actual.contains_key(Path::new("ConfigDumpInfo.xml")),
                "standalone CFE readback emitted database inventory"
            );
            let (files, identical, warnings) =
                compare_source_files(&copy, &rendered, expected, actual, "CFE")?;
            Ok((archive.rows, version, files, identical, warnings))
        })?;
    let mut custody = BoundSourceOutput {
        output: custody,
        source,
        destination: &destination,
        request,
        report,
    };
    let (receipt, cleanup_warning) = write_rows_cfe_with_policy(
        rows,
        &destination,
        &mut || {
            crate::cancel::check()
                .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
        },
        &mut custody,
    )?;
    if let Some(warning) = &cleanup_warning {
        eprintln!("[WARN] CFE опубликован, временный файл требует проверки: {warning}");
    }
    Ok(ImportOutReport {
        output,
        source_version: version.as_str().into(),
        source_files: files,
        identical_files: identical,
        elements: receipt.elements,
        bytes_written: receipt.bytes_written,
        cleanup_warning,
        warnings,
    })
}

fn build(
    request: &ImportOutRequest,
    source: &SourceTree,
    report: &OutputReport,
) -> Result<ImportOutReport> {
    require_ordinary_environment()?;
    ensure!(
        request
            .output
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case("cf")),
        "ordinary config import --out requires a .cf destination"
    );
    let output = std::path::absolute(&request.output)?;
    let custody = SaveCustody::new(output.parent().context("missing CF output parent")?)?;
    let destination = custody
        .canonical_parent
        .join(output.file_name().context("missing CF output filename")?);
    require_disjoint(&source.root, &destination)?;
    absent(&destination)?;
    let _engine = ibcmd_cancel::engine();
    let (rows, version, files, identical, warnings) =
        with_private_payload(request.common.temp.as_deref(), |scratch| {
            let copy = scratch.join("source");
            source.copy(&copy)?;
            let package = discover_source_package(&copy)?;
            ensure!(
                package.intent == PackageIntent::Configuration
                    && package.root_xml == copy.join("Configuration.xml"),
                "standalone config import --out requires an ordinary configuration source"
            );
            validate_output_intent(package.intent, &destination)?;
            let xml = MetadataXml::parse(&fs::read(&package.root_xml)?)?;
            let version =
                Version::from_str(xml.version().context("source XML dialect is absent")?, true)
                    .map_err(anyhow::Error::msg)?;
            let requested = match request.common.platform {
                Some(platform) => {
                    crate::platform::note_export_platform(platform);
                    Some(platform.xml_version())
                }
                None => request.common.source_version,
            };
            ensure!(
                requested.is_none_or(|requested| requested == version),
                "requested platform XML dialect differs from the source"
            );
            let target = request.common.platform.map(|p| p.xml_version().as_str());
            let rows = target_entries(&copy, version, target)?;
            let rendered = scratch.join("rendered");
            let (_, paths) = export_verified_ordinary_cf_entries_to_source(
                "storage:cf-cli",
                rows.iter()
                    .map(|(name, bytes)| (name.clone(), bytes.clone())),
                &rendered,
                version,
            )?;
            let (files, identical, warnings) =
                compare_complete_tree(source, &copy, &rendered, &paths)?;
            Ok((rows, version, files, identical, warnings))
        })?;
    let mut custody = BoundSourceOutput {
        output: custody,
        source,
        destination: &destination,
        request,
        report,
    };
    let (receipt, cleanup_warning) = write_rows_cf_guarded_with_policy(
        rows,
        &destination,
        &mut || {
            crate::cancel::check()
                .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
        },
        &mut custody,
    )?;
    if let Some(warning) = &cleanup_warning {
        eprintln!("[WARN] CF опубликован, временный файл требует проверки: {warning}");
    }
    Ok(ImportOutReport {
        output,
        source_version: version.as_str().into(),
        source_files: files,
        identical_files: identical,
        elements: receipt.elements,
        bytes_written: receipt.bytes_written,
        cleanup_warning,
        warnings,
    })
}

fn finish_success(report: &OutputReport, receipt: &ImportOutReport) -> i32 {
    for warning in &receipt.warnings {
        eprintln!("[WARN] {warning}");
    }
    // The exclusive CF link is already committed. A late failure of the
    // independent supplemental report cannot roll back that valid artifact.
    if let Err(error) = report.write(receipt) {
        let kind = if is_cfe_output(&receipt.output) {
            "CFE"
        } else {
            "CF"
        };
        eprintln!(
            "[WARN] {kind} опубликован: {}; не удалось сохранить дополнительный отчёт: {error:#}",
            receipt.output.display()
        );
    }
    IMPORT.succeed(None, receipt)
}

pub(super) fn run(request: ImportOutRequest) -> i32 {
    IMPORT.start();
    let prepare = || -> Result<_> {
        let root = source_root(&request.source)?;
        require_disjoint(&root, &request.output)?;
        if let Some(report) = &request.common.report {
            require_disjoint(&root, report)?;
        }
        let scratch = request
            .common
            .temp
            .clone()
            .unwrap_or_else(std::env::temp_dir);
        require_scratch_outside(&root, &scratch)?;
        for context in [&request.common.db_path, &request.common.data]
            .into_iter()
            .flatten()
        {
            require_disjoint(context, &request.output)?;
            if let Some(report) = &request.common.report {
                require_disjoint(context, report)?;
            }
            require_scratch_outside(context, &scratch)?;
        }
        let source = SourceTree::open_ordinary(&root)?;
        let report = match request.common.report.as_deref() {
            None => OutputReport::None,
            Some(path) => {
                let mut sources = vec![root];
                sources.extend(
                    [&request.common.db_path, &request.common.data]
                        .into_iter()
                        .flatten()
                        .cloned(),
                );
                OutputReport::Protected(ProtectedReport::prepare_with_sources(
                    &request.output,
                    path,
                    sources,
                )?)
            }
        };
        Ok((source, report))
    };
    let (source, report) = match prepare() {
        Ok(prepared) => prepared,
        Err(error) => return IMPORT.fail_with(&format!("{error:#}"), None),
    };
    let result = if is_cfe_output(&request.output) {
        build_cfe(&request, &source, &report)
    } else {
        build(&request, &source, &report)
    };
    match result {
        Ok(receipt) => finish_success(&report, &receipt),
        Err(error) => report.fail(IMPORT, &format!("{error:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scratch::TestScratch;

    #[test]
    fn cfe_readback_uses_descriptor_slots_and_checks_the_whole_form() -> Result<()> {
        let _engine = ibcmd_cancel::engine();
        let scratch = TestScratch::new("cfe-handler-slots");
        let copy = scratch.join("source");
        let rendered = scratch.join("rendered");
        let path = "CommonForms/Example/Ext/Form.xml";
        for root in [&copy, &rendered] {
            fs::create_dir_all(root.join("CommonForms/Example/Ext"))?;
            fs::write(
                root.join("CommonForms/Example.xml"),
                r#"<MetaDataObject version="2.22"><CommonForm><Properties><ObjectBelonging>Adopted</ObjectBelonging></Properties></CommonForm></MetaDataObject>"#,
            )?;
        }
        let form = |actions: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"><Commands><Command name="Run" id="1">{actions}</Command></Commands></Form>"#
            )
        };
        let compare = |input: &str, output: &str| {
            fs::write(copy.join(path), input)?;
            fs::write(rendered.join(path), output)?;
            compare_source_files(
                &copy,
                &rendered,
                seal_tree(&copy, None, true)?.file_digests(),
                seal_tree(&rendered, None, true)?.file_digests(),
                "CFE",
            )
        };
        let before = r#"<Action callType="Before">Start</Action>"#;
        let after = r#"<Action callType="After">Finish</Action>"#;
        let both = form(&format!("{before}{after}"));
        let duplicate = form(&format!("<Action>Old</Action>{before}{after}"));
        let (_, _, warnings) = compare(&duplicate, &both)?;
        assert_eq!(warnings.len(), 1);
        for part in [path, "Run", "Old"] {
            assert!(warnings[0].contains(part));
        }
        assert!(compare(&duplicate, &both.replace("Run", "Other")).is_err());
        assert!(compare(&both, &duplicate).is_err());
        assert!(
            compare(&form(&format!("{after}{before}")), &both)?
                .2
                .is_empty()
        );
        assert!(compare(&both, &form(after)).is_err());
        Ok(())
    }

    #[test]
    fn cfe_generated_table_bar_requires_an_owned_form_and_matches_the_script() -> Result<()> {
        let _engine = ibcmd_cancel::engine();
        let scratch = TestScratch::new("cfe-table-bar");
        let copy = scratch.join("source");
        let rendered = scratch.join("rendered");
        let path = "CommonForms/Example/Ext/Form.xml";
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"><ChildItems><Table name="Grid" id="1"><ContextMenu name="Menu" id="2"/></Table></ChildItems></Form>"#;
        let config = "<MetaDataObject><Configuration><Properties><ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose><ScriptVariant>English</ScriptVariant></Properties></Configuration></MetaDataObject>";
        for root in [&copy, &rendered] {
            fs::create_dir_all(root.join("CommonForms/Example/Ext"))?;
            fs::write(root.join("Configuration.xml"), config)?;
        }
        fs::write(copy.join(path), form)?;
        for (owner, name, accepted) in [
            ("Own", "GridCommandBar", true),
            ("Adopted", "GridCommandBar", false),
            ("Own", "Other", false),
        ] {
            for root in [&copy, &rendered] {
                fs::write(
                    root.join("CommonForms/Example.xml"),
                    format!(
                        r#"<MetaDataObject version="2.21"><CommonForm><Properties><ObjectBelonging>{owner}</ObjectBelonging></Properties></CommonForm></MetaDataObject>"#
                    ),
                )?;
            }
            fs::write(
                rendered.join(path),
                form.replace(
                    "</Table>",
                    &format!(r#"<AutoCommandBar name="{name}" id="3"/></Table>"#),
                ),
            )?;
            let result = compare_source_files(
                &copy,
                &rendered,
                seal_tree(&copy, None, true)?.file_digests(),
                seal_tree(&rendered, None, true)?.file_digests(),
                "CFE",
            );
            assert_eq!(result.is_ok(), accepted, "{owner} {name}: {result:?}");
        }
        Ok(())
    }

    #[test]
    fn cfe_source_and_report_commit_boundaries_preserve_valid_artifact() {
        let _export = crate::test_scratch::extension_export_lock();
        let scratch = TestScratch::new("standalone-cfe-custody");
        let root = scratch.join("source");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-evidence/extension-empty/native-8.3.27");
        fs::create_dir_all(root.join("Languages")).unwrap();
        fs::copy(
            fixture.join("Configuration.xml"),
            root.join("Configuration.xml"),
        )
        .unwrap();
        fs::copy(
            fixture.join("Language.xml"),
            root.join("Languages/Русский.xml"),
        )
        .unwrap();
        let temp = scratch.join("temp");
        fs::create_dir(&temp).unwrap();
        let request = ImportOutRequest {
            source: root.clone(),
            output: scratch.join("out.cfe"),
            common: super::super::Common {
                temp: Some(temp.clone()),
                ..Default::default()
            },
        };
        let source = SourceTree::open_ordinary(&root).unwrap();
        let original = fs::read(root.join("Configuration.xml")).unwrap();
        fs::write(root.join("Configuration.xml"), b"different source preimage").unwrap();
        assert!(build_cfe(&request, &source, &OutputReport::None).is_err());
        assert!(!request.output.exists());
        fs::write(root.join("Configuration.xml"), &original).unwrap();
        let source = SourceTree::open_ordinary(&root).unwrap();
        let make_report = |path: &Path| {
            OutputReport::Protected(
                ProtectedReport::prepare_with_sources(&request.output, path, vec![root.clone()])
                    .unwrap(),
            )
        };
        let pre = scratch.join("pre.json");
        let protected = make_report(&pre);
        fs::write(&pre, b"foreign precommit").unwrap();
        assert!(build_cfe(&request, &source, &protected).is_err());
        assert!(!request.output.exists());
        assert_eq!(fs::read(&pre).unwrap(), b"foreign precommit");
        assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);

        let late = scratch.join("late.json");
        let report = make_report(&late);
        let receipt = build_cfe(&request, &source, &report).unwrap();
        let checked = fs::read(&request.output).unwrap();
        fs::write(&late, b"foreign late report").unwrap();
        assert_eq!(finish_success(&report, &receipt), 0);
        assert_eq!(fs::read(&request.output).unwrap(), checked);
        assert_eq!(fs::read(&late).unwrap(), b"foreign late report");
        source.verify().unwrap();
        assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
        assert!(!fs::read_dir(&*scratch).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp")
        }));
    }

    #[test]
    fn report_collision_before_commit_refuses_and_late_failure_keeps_cf() {
        // The ordinary readback must not observe another test's active extension.
        let _export = crate::test_scratch::extension_export_lock();
        let scratch = TestScratch::new("ordinary-import-out-report");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase/empty-xml-8.3.27");
        let source = SourceTree::open_ordinary(&root).unwrap();
        let temp = scratch.join("temp");
        fs::create_dir(&temp).unwrap();
        let request = ImportOutRequest {
            source: root.clone(),
            output: scratch.join("out.cf"),
            common: super::super::Common {
                temp: Some(temp.clone()),
                ..Default::default()
            },
        };
        let report_path = scratch.join("occupied.json");
        let make_report = |path: &Path| {
            OutputReport::Protected(
                ProtectedReport::prepare_with_sources(&request.output, path, vec![root.clone()])
                    .unwrap(),
            )
        };
        let report = make_report(&report_path);
        fs::write(&report_path, b"foreign precommit").unwrap();
        assert!(build(&request, &source, &report).is_err());
        assert!(!request.output.exists());
        assert_eq!(fs::read(&report_path).unwrap(), b"foreign precommit");
        assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
        assert!(!fs::read_dir(&*scratch).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("ibcmd-cf-bootstrap")
        }));

        let late_path = scratch.join("late.json");
        let late_report = make_report(&late_path);
        let receipt = build(&request, &source, &late_report).unwrap();
        let original_cf = fs::read(&request.output).unwrap();
        fs::write(&late_path, b"foreign postcommit").unwrap();
        assert_eq!(finish_success(&late_report, &receipt), 0);
        assert_eq!(fs::read(&request.output).unwrap(), original_cf);
        assert_eq!(fs::read(&late_path).unwrap(), b"foreign postcommit");
        source.verify().unwrap();
        assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
    }
}
