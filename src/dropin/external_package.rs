//! Native root-XML spelling of the existing standalone EPF/ERF compiler.
//! The selected source closure and the finished archive are proved separately.
use super::{
    IMPORT, OutputReport,
    extension_bundle_import::source::SourceArchive,
    extension_output::{SourceTree, seal_tree, with_private_payload},
    extension_save::{SaveCustody, absent},
    parse::ImportOutRequest,
    protected_report::{ProtectedReport, require_disjoint, require_scratch_outside},
};
use crate::{
    compiler::artifact::{PackageIntent, discover_source_package, validate_output_intent},
    external::{ExternalKind, export::detect_in_archive},
    infobase::export_commands::validate_unlinked_path,
    legacy_version::InfobaseConfigSourceVersion as Version,
    metadata_model::xml::MetadataXml,
    mssql::strict_source_content_equal,
};
use anyhow::{Context, Result, ensure};
use ibcmd_cf::{
    archive::PackedCfArchive, bootstrap::BootstrapPublicationCustody,
    export::StorageExportDisposition,
};
use ibcmd_core::{artifact::StorageProfileId, source_policy::SourceOperationPolicy};
use ibcmd_restructure::configuration_service::{
    inflate_complete_row, parse_version_plain, parse_versions_plain,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

pub(super) fn is_external_output(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("epf") || extension.eq_ignore_ascii_case("erf")
        })
}

#[derive(Serialize)]
struct Report {
    output: PathBuf,
    package_kind: &'static str,
    source_version: String,
    source_files: usize,
    identical_files: usize,
    elements: usize,
    bytes_written: u64,
    cleanup_warning: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
}

fn require_environment() -> Result<()> {
    super::import_out::require_ordinary_environment()?;
    for variable in [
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
            "external package output cannot use research override {variable}"
        );
    }
    Ok(())
}

fn protected_paths(source: &SourceTree, request: &ImportOutRequest) -> Result<Vec<PathBuf>> {
    let mut paths = source.external_paths()?.to_vec();
    paths.extend(
        [&request.common.db_path, &request.common.data]
            .into_iter()
            .flatten()
            .cloned(),
    );
    Ok(paths)
}

fn compare_tree(
    source: &SourceTree,
    copy: &Path,
    rendered: &Path,
) -> Result<(usize, usize, Vec<String>)> {
    let expected = source.witness.file_digests();
    let witness = seal_tree(rendered, None, true)?;
    witness.require_complete_source_paths()?;
    let actual = witness.file_digests();
    ensure!(
        expected.keys().eq(actual.keys()),
        "compiled external package source paths differ from complete selected input"
    );
    let mut identical = 0;
    let mut warnings = Vec::new();
    for (path, digest) in &expected {
        crate::cancel::check()?;
        if actual.get(path) == Some(digest) {
            identical += 1;
            continue;
        }
        let relative = path.to_str().context("non-UTF8 external source path")?;
        let before = fs::read(copy.join(path))?;
        let after = fs::read(rendered.join(path))?;
        let hash = |data: &[u8]| (data.len() as u64, <[u8; 32]>::from(Sha256::digest(data)));
        ensure!(
            hash(&before) == *digest && actual.get(path) == Some(&hash(&after)),
            "external comparison bytes changed: {relative}"
        );
        let relative = relative.replace('\\', "/");
        let same = if relative.ends_with("/Ext/Form.xml") {
            let equal =
                |source: &[u8]| crate::mssql::external_form_equal(&relative, &after, source);
            equal(&before)
                || crate::extension::build::projected_handlers_match(
                    copy,
                    &relative,
                    &before,
                    equal,
                    &mut warnings,
                )
        } else {
            strict_source_content_equal(&relative, &after, &before)
        };
        ensure!(same, "compiled external package differs at {relative}");
    }
    Ok((expected.len(), identical, warnings))
}

/// The builder owns its generated service envelopes. Verify their complete
/// framing and original inventory separately from source-body readback;
/// the legacy external report does not classify these as authored files.
fn verify_archive(
    archive: &PackedCfArchive,
    kind: ExternalKind,
    name: &str,
) -> Result<BTreeSet<String>> {
    let main =
        detect_in_archive(archive)?.context("compiled archive is not an external package")?;
    ensure!(
        main.kind == kind && main.name == name,
        "compiled external package identity differs"
    );
    let mut rows = BTreeMap::new();
    for entry in archive.entries() {
        ensure!(
            rows.insert(entry.name().to_ascii_lowercase(), entry.payload())
                .is_none(),
            "aliased external archive entry"
        );
    }
    let names = rows.keys().cloned().collect::<BTreeSet<_>>();
    let service = |name: &str| -> Result<Vec<u8>> {
        inflate_complete_row(
            rows.get(name)
                .copied()
                .with_context(|| format!("missing external service {name}"))?,
        )
    };
    let root = service("root")?;
    let root = crate::external::brace::strip_bom(std::str::from_utf8(&root)?).trim();
    let (fields, end) =
        crate::external::brace::fields(root, 0).context("invalid external root framing")?;
    ensure!(
        end == root.len()
            && fields.first() == Some(&"2")
            && fields
                .get(1)
                .is_some_and(|id| id.eq_ignore_ascii_case(&main.main_uuid))
            && (fields.len() == 2 || fields.len() == 3 && fields[2].is_empty()),
        "unclassified external root envelope"
    );
    parse_version_plain(&service("version")?)?;
    parse_versions_plain(&service("versions")?)?.validate_initial_inventory(&names)?;
    let copyinfo = service("copyinfo")?;
    ibcmd_restructure::brace::parse_row_strict(&copyinfo)?;
    crate::external::copyinfo::parse(std::str::from_utf8(&copyinfo)?)?;
    Ok(names)
}

fn verify_reader_report(
    report: &crate::mssql_dump::StorageImageSourceExportReport,
    archive_names: &BTreeSet<String>,
) -> Result<()> {
    let rows = &report.storage;
    let names = rows
        .entries
        .iter()
        .map(|row| row.logical_name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    ensure!(
        rows.physical_entries == archive_names.len()
            && rows.entries.len() == archive_names.len()
            && names == *archive_names,
        "external source reader did not account for every archive entry"
    );
    for row in &rows.entries {
        ensure!(
            row.disposition == StorageExportDisposition::Supported
                || (row.disposition == StorageExportDisposition::Opaque
                    && matches!(row.logical_name.as_str(), "root" | "version" | "versions")),
            "unrepresented external archive entry {}",
            row.logical_name
        );
    }
    Ok(())
}

/// Cleanup of an owned, bound temporary file only. A valid, already linked
/// archive is never removed because its supplemental cleanup/report failed.
struct TemporaryPackage {
    path: PathBuf,
    custody: SaveCustody,
    bound: bool,
    published: bool,
}

impl TemporaryPackage {
    /// Bind the re-opened regular file to the exclusive temporary name and
    /// verify every byte. On Windows the held read handle also denies write
    /// and delete sharing through the final link.
    fn open_verified(&self, bytes: &[u8]) -> Result<File> {
        validate_unlinked_path(&self.path)?;
        self.custody.check_temporary(&self.path, None)?;
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1);
        }
        let mut file = options.open(&self.path)?;
        self.custody.check_temporary(&self.path, Some(&file))?;
        verify_bytes(&mut file, bytes, true)?;
        self.custody.check_temporary(&self.path, Some(&file))?;
        Ok(file)
    }

    fn cleanup(&self) -> Result<()> {
        validate_unlinked_path(&self.path)?;
        self.custody.check_temporary(&self.path, None)?;
        fs::remove_file(&self.path)?;
        ensure!(
            matches!(fs::symlink_metadata(&self.path), Err(error) if error.kind() == std::io::ErrorKind::NotFound),
            "package temporary remains at {}",
            self.path.display()
        );
        Ok(())
    }
}

fn verify_bytes(file: &mut File, bytes: &[u8], cancellable: bool) -> Result<()> {
    let expected_len = u64::try_from(bytes.len())?;
    ensure!(
        file.metadata()?.len() == expected_len,
        "temporary package length differs from the verified bytes"
    );
    file.seek(SeekFrom::Start(0))?;
    let mut block = [0u8; 65536];
    for part in bytes.chunks(block.len()) {
        if cancellable {
            crate::cancel::check()?;
        }
        file.read_exact(&mut block[..part.len()])?;
        ensure!(
            &block[..part.len()] == part,
            "temporary package differs from the verified bytes"
        );
    }
    ensure!(
        file.read(&mut block[..1])? == 0 && file.metadata()?.len() == expected_len,
        "temporary package length changed during verification"
    );
    Ok(())
}

impl Drop for TemporaryPackage {
    fn drop(&mut self) {
        if self.bound && !self.published {
            if let Err(error) = self.cleanup() {
                eprintln!(
                    "[WARN] package temporary cleanup requires verification: {}: {error:#}",
                    self.path.display()
                );
            }
        }
    }
}

fn publish_verified_bytes(
    bytes: &[u8],
    destination: &Path,
    custody: SaveCustody,
    before_publish: impl FnOnce() -> Result<()>,
) -> Result<Option<String>> {
    crate::cancel::check()?;
    custody.check_parent()?;
    validate_unlinked_path(&custody.canonical_parent)?;
    absent(destination)?;
    let path = custody.canonical_parent.join(format!(
        ".ibcmd-external-package-{}.tmp",
        uuid::Uuid::new_v4()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let file = options.open(&path)?;
    let mut guard = TemporaryPackage {
        path,
        custody,
        bound: false,
        published: false,
    };
    // The writer is consumed by this scope, so its non-delete-share handle
    // closes before the cleanup guard runs on either error or unwinding.
    (|mut writer: File| -> Result<()> {
        guard
            .custody
            .bind_temporary(&guard.path, &writer)
            .with_context(|| {
                format!(
                    "unbound package temporary retained at {}",
                    guard.path.display()
                )
            })?;
        guard.bound = true;
        for part in bytes.chunks(65536) {
            crate::cancel::check()?;
            writer.write_all(part)?;
        }
        writer.flush()?;
        writer.sync_all()?;
        Ok(())
    })(file)?;
    drop(guard.open_verified(bytes)?);
    crate::cancel::check()?;
    before_publish()?;
    // A source/report callback may take a long time. Identity alone does
    // not prove that the candidate's content is still the verified package.
    crate::cancel::check()?;
    let mut held = guard.open_verified(bytes)?;
    guard.custody.check_temporary(&guard.path, Some(&held))?;
    crate::cancel::check()?;
    fs::hard_link(&guard.path, destination)
        .with_context(|| format!("failed to exclusively publish {}", destination.display()))?;
    guard.published = true;
    (|| -> Result<()> {
        guard.custody.check_published(destination)?;
        verify_bytes(&mut held, bytes, false)?;
        guard.custody.check_published(destination)?;
        Ok(())
    })()
    .with_context(|| {
        format!(
            "published package requires verification: {}",
            destination.display()
        )
    })?;
    drop(held);
    let cleanup = guard.cleanup();
    Ok(cleanup
        .err()
        .map(|error| format!("{}: {error:#}", guard.path.display())))
}

fn build(request: &ImportOutRequest, source: &SourceTree, report: &OutputReport) -> Result<Report> {
    require_environment()?;
    let protected = protected_paths(source, request)?;
    let output = std::path::absolute(&request.output)?;
    let parent = output.parent().context("missing package output parent")?;
    validate_unlinked_path(parent)?;
    let custody = SaveCustody::new(parent)?;
    let destination = custody.canonical_parent.join(
        output
            .file_name()
            .context("missing package output filename")?,
    );
    for path in &protected {
        require_disjoint(path, &destination)?;
    }
    absent(&destination)?;
    let _engine = ibcmd_cancel::engine();
    let root = protected[0].file_name().context("external root filename")?;
    let name = protected[0]
        .file_stem()
        .and_then(|name| name.to_str())
        .context("external root name")?;
    let (bytes, kind, version, files, identical, elements, warnings) =
        with_private_payload(request.common.temp.as_deref(), |scratch| {
            let copy = scratch.join("source");
            source.copy(&copy)?;
            let xml_path = copy.join(root);
            let package = discover_source_package(&xml_path)?;
            let kind = match package.intent {
                PackageIntent::ExternalDataProcessor => ExternalKind::DataProcessor,
                PackageIntent::ExternalReport => ExternalKind::Report,
                _ => anyhow::bail!("external import --out requires an external package root"),
            };
            validate_output_intent(package.intent, &destination)?;
            let xml = MetadataXml::parse(&fs::read(&xml_path)?)?;
            ensure!(
                xml.object()?
                    .child("Properties")
                    .and_then(|props| props.child("Name"))
                    .is_some_and(|declared| declared.text == name),
                "external root filename differs from the declared object name"
            );
            let version = match xml.version() {
                Some("2.20") => Version::V2_20,
                Some("2.21") => Version::V2_21,
                _ => anyhow::bail!("unclassified external root XML dialect"),
            };
            let requested = match request.common.platform {
                Some(platform) => {
                    crate::platform::note_export_platform(platform);
                    Some(platform.xml_version())
                }
                None => request.common.source_version,
            };
            ensure!(
                requested.is_none_or(|requested| requested == version),
                "requested platform XML dialect differs from external source"
            );
            let built = scratch.join(if kind == ExternalKind::DataProcessor {
                "candidate.epf"
            } else {
                "candidate.erf"
            });
            crate::load::build_external_in(&xml_path, &built, version, scratch)
                .map_err(|error| anyhow::anyhow!("{error}"))?
                .context("no external package was compiled")?;
            let mut package_source = SourceArchive::open(&built)?;
            let archive = package_source.decode_packed_profile(
                StorageProfileId::parse("storage:cf-cli")?,
                0,
                SourceOperationPolicy::Source,
            )?;
            let names = verify_archive(&archive, kind, name)?;
            let rendered = scratch.join("rendered");
            let reader =
                crate::external::export::export_if_external(&archive, &rendered, false, version)?
                    .context("compiled package reader refused the external kind")?;
            verify_reader_report(&reader, &names)?;
            let (files, identical, warnings) = compare_tree(source, &copy, &rendered)?;
            let bytes = package_source.read_bound_bytes()?;
            package_source.verify()?;
            Ok((
                bytes,
                kind,
                version,
                files,
                identical,
                names.len(),
                warnings,
            ))
        })?;
    let cleanup_warning = publish_verified_bytes(&bytes, &destination, custody, || {
        source.verify()?;
        validate_unlinked_path(parent)?;
        for path in &protected {
            require_disjoint(path, &request.output)?;
            require_disjoint(path, &destination)?;
        }
        if let OutputReport::Protected(report) = report {
            report.verify()?;
        }
        Ok(())
    })?;
    if let Some(warning) = &cleanup_warning {
        eprintln!("[WARN] package published; temporary cleanup requires verification: {warning}");
    }
    Ok(Report {
        output,
        package_kind: kind.external_kind(),
        source_version: version.as_str().into(),
        source_files: files,
        identical_files: identical,
        elements,
        bytes_written: bytes.len() as u64,
        cleanup_warning,
        warnings,
    })
}

pub(super) fn run(request: ImportOutRequest) -> i32 {
    IMPORT.start();
    let prepare = || -> Result<_> {
        let source = SourceTree::open_external(&request.source)?;
        let paths = protected_paths(&source, &request)?;
        let scratch = request
            .common
            .temp
            .clone()
            .unwrap_or_else(std::env::temp_dir);
        for path in &paths {
            require_disjoint(path, &request.output)?;
            if let Some(report) = &request.common.report {
                require_disjoint(path, report)?;
            }
            require_scratch_outside(path, &scratch)?;
        }
        let report = match request.common.report.as_deref() {
            Some(path) => OutputReport::Protected(ProtectedReport::prepare_with_sources(
                &request.output,
                path,
                paths,
            )?),
            None => OutputReport::None,
        };
        Ok((source, report))
    };
    let (source, report) = match prepare() {
        Ok(value) => value,
        Err(error) => return IMPORT.fail_with(&format!("{error:#}"), None),
    };
    match build(&request, &source, &report) {
        Ok(receipt) => {
            for warning in &receipt.warnings {
                eprintln!("[WARN] {warning}");
            }
            if let Err(error) = report.write(&receipt) {
                eprintln!(
                    "[WARN] external package published: {}; supplemental report failed: {error:#}",
                    receipt.output.display()
                );
            }
            IMPORT.succeed(None, &receipt)
        }
        Err(error) => report.fail(IMPORT, &format!("{error:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scratch::TestScratch;

    #[test]
    fn external_readback_checks_every_slot_and_reports_only_discarded_names() -> Result<()> {
        let _engine = ibcmd_cancel::engine();
        let scratch = TestScratch::new("external-handler-slots");
        let copy = scratch.join("source");
        let rendered = scratch.join("rendered");
        let path = "Example/Forms/F/Ext/Form.xml";
        for root in [&copy, &rendered] {
            fs::create_dir_all(root.join("Example/Forms/F/Ext"))?;
            fs::write(root.join("Example.xml"), "<MetaDataObject/>")?;
            fs::write(
                root.join("Example/Forms/F.xml"),
                r#"<MetaDataObject version="2.20"><Form><Properties/></Form></MetaDataObject>"#,
            )?;
        }
        let form = |events: &str| {
            format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Events>{events}</Events><AutoTitle>true</AutoTitle></Form>"#
            )
        };
        let compare = |input: &str, output: &str| {
            fs::write(copy.join(path), input)?;
            fs::write(rendered.join(path), output)?;
            let source = SourceTree::open_external(&copy.join("Example.xml"))?;
            compare_tree(&source, &copy, &rendered)
        };
        let first = r#"<Event name="OnOpen">Start</Event>"#;
        let last = r#"<Event name="OnOpen">Finish</Event>"#;
        let duplicate = form(&format!("{first}{last}"));
        let kept = form(last);
        let (_, _, warnings) = compare(&duplicate, &kept)?;
        assert_eq!(warnings.len(), 1);
        for part in [path, "OnOpen", "Start"] {
            assert!(warnings[0].contains(part));
        }
        assert!(compare(&duplicate, &kept.replace("true", "false")).is_err());
        let both = form(
            r#"<Event name="OnOpen" callType="Before">Start</Event><Event name="OnOpen" callType="After">Finish</Event>"#,
        );
        assert!(compare(&both, &duplicate)?.2.is_empty());
        assert!(compare(&both, &kept).is_err());
        Ok(())
    }

    #[test]
    fn selected_companion_case_alias_is_not_an_unrelated_sibling() {
        let _engine = ibcmd_cancel::engine();
        let scratch = TestScratch::new("external-package-alias");
        let xml = scratch.join("Thing.xml");
        fs::write(&xml, b"root").unwrap();
        let alias = scratch.join("thing");
        fs::create_dir(&alias).unwrap();
        fs::write(alias.join("body.xml"), b"companion").unwrap();
        match SourceTree::open_external(&xml) {
            Ok(_) => panic!("case-aliased external companion was ignored"),
            Err(error) => assert!(format!("{error:#}").contains("case-aliased")),
        }
    }

    #[test]
    fn byte_publication_rechecks_preimage_and_never_clobbers() {
        let _engine = ibcmd_cancel::engine();
        let scratch = TestScratch::new("external-package-publication");
        let output = scratch.join("out.epf");
        let custody = || SaveCustody::new(output.parent().unwrap()).unwrap();
        let destination = custody().canonical_parent.join("out.epf");
        assert!(
            publish_verified_bytes(b"verified candidate", &destination, custody(), || {
                anyhow::bail!("selected source changed before commit")
            })
            .is_err()
        );
        assert!(!output.exists());
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 0);
        assert!(
            publish_verified_bytes(b"verified candidate", &destination, custody(), || Ok(()))
                .unwrap()
                .is_none()
        );
        assert_eq!(fs::read(&output).unwrap(), b"verified candidate");
        assert!(
            publish_verified_bytes(b"other artifact", &destination, custody(), || Ok(())).is_err()
        );
        assert_eq!(fs::read(&output).unwrap(), b"verified candidate");
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 1);
    }

    #[test]
    fn byte_publication_refuses_changed_temporary_contents_before_commit() {
        let _engine = ibcmd_cancel::engine();
        let scratch = TestScratch::new("external-package-content-check");
        let output = scratch.join("out.epf");
        let custody = SaveCustody::new(output.parent().unwrap()).unwrap();
        let destination = custody.canonical_parent.join("out.epf");
        let result = publish_verified_bytes(b"verified candidate", &destination, custody, || {
            // Simulate a failed precommit integrity check on an owned test
            // file; filesystem identity and byte length are unchanged.
            let staged = fs::read_dir(&*scratch)?.next().unwrap()?.path();
            fs::write(staged, b"replaced candidate")?;
            Ok(())
        });
        assert!(result.is_err());
        assert!(!output.exists());
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 0);
    }

    #[test]
    fn byte_publication_refuses_cancellation_at_commit_boundary() {
        // The flag also reaches parallel manifest readers during their fixture
        // setup, before the public command has taken the engine lock.
        const CHILD: &str = "IBCMD_EXTERNAL_PACKAGE_CANCEL_TEST_CHILD";
        const TEST: &str = "dropin::external_package::tests::byte_publication_refuses_cancellation_at_commit_boundary";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", TEST, "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed; 0 failed"),
                "{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr),
            );
            return;
        }
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let _engine = ibcmd_cancel::engine();
        let flag = Arc::new(AtomicBool::new(false));
        let _scope = ibcmd_cancel::scope(flag.clone());
        let scratch = TestScratch::new("external-package-cancel-commit");
        let output = scratch.join("out.epf");
        let custody = SaveCustody::new(output.parent().unwrap()).unwrap();
        let destination = custody.canonical_parent.join("out.epf");
        let result = publish_verified_bytes(b"verified candidate", &destination, custody, || {
            flag.store(true, Ordering::Relaxed);
            Ok(())
        });
        assert!(ibcmd_cancel::is_cancelled(&result.unwrap_err()));
        assert!(!output.exists());
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 0);
    }
}
