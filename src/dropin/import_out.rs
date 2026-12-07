//! Native spelling of verified, standalone ordinary XML to CF compilation.
use super::{
    IMPORT, OutputReport,
    extension_output::{SourceTree, seal_tree, with_private_payload},
    extension_save::{SaveCustody, absent},
    parse::ImportOutRequest,
    protected_report::{ProtectedReport, require_disjoint, require_scratch_outside},
};
use crate::{
    compiler::artifact::{PackageIntent, discover_source_package, validate_output_intent},
    legacy_version::InfobaseConfigSourceVersion as Version,
    metadata_model::xml::MetadataXml,
    mssql::{base_free_cf::base_free_entries, strict_source_content_equal},
    mssql_dump::{
        config_save::write_rows_cf_guarded_with_policy,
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
) -> Result<(usize, usize)> {
    let inventory = Path::new("ConfigDumpInfo.xml");
    let mut expected = source.witness.file_digests();
    expected.remove(inventory);
    let mut actual = seal_tree(rendered, Some(paths), true)?.file_digests();
    ensure!(
        actual.remove(inventory).is_some(),
        "compiled CF omitted its dump inventory"
    );
    ensure!(
        actual.keys().eq(expected.keys()),
        "compiled CF source paths differ from the complete input"
    );
    let mut identical = 0;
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
        ensure!(
            strict_source_content_equal(relative, &rendered_bytes, &source_bytes),
            "compiled CF differs at {relative}"
        );
    }
    Ok((expected.len(), identical))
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
    let (rows, version, files, identical) =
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
            let rows = base_free_entries(&copy, version)?;
            let rendered = scratch.join("rendered");
            let (_, paths) = export_verified_ordinary_cf_entries_to_source(
                "storage:cf-cli",
                rows.iter()
                    .map(|(name, bytes)| (name.clone(), bytes.clone())),
                &rendered,
                version,
            )?;
            let (files, identical) = compare_complete_tree(source, &copy, &rendered, &paths)?;
            Ok((rows, version, files, identical))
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
    })
}

fn finish_success(report: &OutputReport, receipt: &ImportOutReport) -> i32 {
    // The exclusive CF link is already committed. A late failure of the
    // independent supplemental report cannot roll back that valid artifact.
    if let Err(error) = report.write(receipt) {
        eprintln!(
            "[WARN] CF опубликован: {}; не удалось сохранить дополнительный отчёт: {error:#}",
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
    match build(&request, &source, &report) {
        Ok(receipt) => finish_success(&report, &receipt),
        Err(error) => report.fail(IMPORT, &format!("{error:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scratch::TestScratch;

    #[test]
    fn report_collision_before_commit_refuses_and_late_failure_keeps_cf() {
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
