//! Complete own extension directory bundle output, shared by physical readers.
use super::extension_output::atomic_output;
use crate::{
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::{StorageImageSourceExportReport, extension::BaseIndexProvider},
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use ibcmd_core::storage::StorageImage;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub(crate) struct ExtensionBundleReport {
    pub output_dir: PathBuf,
    pub extensions: Vec<ExtensionBundleEntry>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ExtensionBundleEntry {
    pub name: String,
    pub source_version: String,
    pub files_written: usize,
    pub logical_entries: usize,
}

/// A portable directory name is safe on both Windows and Unix (including
/// Win32 device aliases). Do not rename registered extensions to make them fit.
fn validate_name(name: &str) -> Result<()> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(*prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    ensure!(
        !name.is_empty()
            && name != "."
            && name != ".."
            && name.trim_end_matches([' ', '.']) == name
            && !name
                .chars()
                .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
            && !device
            && matches!(
                Path::new(name).components().next(),
                Some(std::path::Component::Normal(_))
            )
            && Path::new(name).components().count() == 1,
        "extension name {name:?} is not a portable directory name"
    );
    Ok(())
}

pub(crate) fn render_image(
    image: &StorageImage,
    output: &Path,
    version: Version,
    base: BaseIndexProvider,
) -> Result<StorageImageSourceExportReport> {
    let report = crate::mssql_dump::extension::export_extension_image_to_source_with_policy(
        image,
        output,
        version,
        Some(base),
        ibcmd_core::source_policy::SourceOperationPolicy::Source,
    )?;
    ensure!(
        report.storage.failed == 0
            && report.storage.opaque == 0
            && report.storage.supported == report.storage.logical_entries
            && report.storage.entries.len() == report.storage.logical_entries,
        "extension writer is incomplete: {} failed and {} opaque storage rows",
        report.storage.failed,
        report.storage.opaque
    );
    for required in ["Configuration.xml", "ConfigDumpInfo.xml"] {
        ensure!(
            fs::symlink_metadata(output.join(required))?
                .file_type()
                .is_file(),
            "extension writer omitted {required}"
        );
    }
    Ok(report)
}

/// The backend must register its complete inventory before rendering a child.
/// The callback returns only after its protected read has completed.
pub(crate) struct BundleWriter {
    root: PathBuf,
    expected: Option<BTreeSet<String>>,
    created: BTreeMap<String, ChildWitness>,
    completed: BTreeSet<String>,
    entries: Vec<ExtensionBundleEntry>,
}

#[derive(Debug, PartialEq, Eq)]
struct FileWitness {
    identity: FileIdentity,
    len: u64,
    digest: [u8; 32],
}

#[derive(Debug, PartialEq, Eq)]
struct TreeWitness {
    directories: BTreeMap<PathBuf, FileIdentity>,
    files: BTreeMap<PathBuf, FileWitness>,
}

struct ChildWitness {
    identity: FileIdentity,
    complete: Option<TreeWitness>,
}

fn report_paths(report: &StorageImageSourceExportReport) -> Result<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::from([PathBuf::from("ConfigDumpInfo.xml")]);
    for output in report
        .storage
        .entries
        .iter()
        .flat_map(|entry| &entry.outputs)
    {
        let path = PathBuf::from(output);
        ensure!(
            !path.as_os_str().is_empty()
                && path
                    .components()
                    .all(|component| matches!(component, std::path::Component::Normal(_))),
            "unclassified extension output path {output:?}"
        );
        files.insert(path);
    }
    ensure!(
        files.contains(Path::new("Configuration.xml")),
        "missing root output report"
    );
    Ok(files)
}

fn read_file_witness(path: &Path, cooperative: bool) -> Result<FileWitness> {
    crate::infobase::export_commands::validate_unlinked_path(path)?;
    let mut held = open_parent_guard(path)?;
    let identity = file_identity(&held)?;
    let before = held.metadata()?;
    ensure!(before.is_file(), "unclassified extension output file");
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 16 * 1024];
    let mut len = 0_u64;
    loop {
        if cooperative {
            crate::cancel::check()?;
        }
        let count = held.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        len = len
            .checked_add(u64::try_from(count)?)
            .context("source length overflow")?;
        hasher.update(&buffer[..count]);
    }
    crate::infobase::export_commands::validate_unlinked_path(path)?;
    ensure!(
        len == before.len()
            && held.metadata()?.len() == len
            && file_identity(&open_parent_guard(path)?)? == identity,
        "extension output file identity or length changed"
    );
    Ok(FileWitness {
        identity,
        len,
        digest: hasher.finalize().into(),
    })
}

fn seal_tree(
    root: &Path,
    expected: Option<&BTreeSet<PathBuf>>,
    cooperative: bool,
) -> Result<TreeWitness> {
    let mut witness = TreeWitness {
        directories: BTreeMap::new(),
        files: BTreeMap::new(),
    };
    let mut pending = vec![root.to_owned()];
    while let Some(directory) = pending.pop() {
        if cooperative {
            crate::cancel::check()?;
        }
        crate::infobase::export_commands::validate_unlinked_path(&directory)?;
        let guard = open_parent_guard(&directory)?;
        let identity = file_identity(&guard)?;
        ensure!(
            guard.metadata()?.is_dir(),
            "unclassified extension output directory"
        );
        let relative = directory.strip_prefix(root)?.to_owned();
        ensure!(
            witness
                .directories
                .insert(relative, identity.clone())
                .is_none(),
            "duplicate extension output directory"
        );
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            crate::infobase::export_commands::validate_unlinked_path(&path)?;
            if kind.is_dir() {
                pending.try_reserve(1)?;
                pending.push(path);
            } else if kind.is_file() {
                let relative = path.strip_prefix(root)?.to_owned();
                ensure!(
                    witness
                        .files
                        .insert(relative, read_file_witness(&path, cooperative)?)
                        .is_none(),
                    "duplicate extension output file"
                );
            } else {
                anyhow::bail!("unclassified extension output entry");
            }
        }
        ensure!(
            file_identity(&open_parent_guard(&directory)?)? == identity,
            "extension output directory identity changed"
        );
    }
    if let Some(files) = expected {
        let mut directories = BTreeSet::from([PathBuf::new()]);
        for file in files {
            directories.extend(file.ancestors().skip(1).map(Path::to_owned));
        }
        ensure!(
            witness.files.keys().eq(files.iter())
                && witness.directories.keys().eq(directories.iter()),
            "extension output tree differs from the complete writer report"
        );
    }
    Ok(witness)
}

/// A replaced or unclassified stage entry is not owned scratch. The atomic
/// publisher preserves its stage instead of recursively deleting that entry.
#[derive(Debug)]
pub(super) struct UnboundBundleTree;

impl std::fmt::Display for UnboundBundleTree {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("extension bundle staging custody could not be confirmed")
    }
}

impl std::error::Error for UnboundBundleTree {}

impl BundleWriter {
    pub(crate) fn register_names<'a>(
        &mut self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<()> {
        ensure!(
            self.expected.is_none(),
            "extension bundle inventory already registered"
        );
        let mut exact = BTreeSet::new();
        let mut folded = BTreeSet::new();
        for name in names {
            crate::cancel::check()?;
            validate_name(name)?;
            ensure!(
                exact.insert(name.to_owned()) && folded.insert(name.to_lowercase()),
                "extension names collide in the bundle"
            );
        }
        self.entries.try_reserve_exact(exact.len())?;
        self.expected = Some(exact);
        Ok(())
    }

    pub(crate) fn write_image(
        &mut self,
        name: &str,
        image: &StorageImage,
        version: Version,
        base: BaseIndexProvider,
    ) -> Result<()> {
        let expected = self
            .expected
            .as_ref()
            .context("extension bundle has no inventory")?;
        ensure!(
            expected.contains(name) && !self.created.contains_key(name),
            "unregistered or duplicate bundle child {name:?}"
        );
        crate::cancel::check()?;
        let child = self.root.join(name);
        fs::create_dir(&child)?;
        let guard = open_parent_guard(&child)?;
        let identity = file_identity(&guard)?;
        self.created.insert(
            name.to_owned(),
            ChildWitness {
                identity: identity.clone(),
                complete: None,
            },
        );
        let report = render_image(image, &child, version, base)?;
        ensure!(
            file_identity(&open_parent_guard(&child)?)? == identity,
            "extension bundle child identity changed"
        );
        let expected_paths = report_paths(&report).context(UnboundBundleTree)?;
        let witness = seal_tree(&child, Some(&expected_paths), true).context(UnboundBundleTree)?;
        let files_written = witness.files.len();
        self.created
            .get_mut(name)
            .context("extension bundle child disappeared")?
            .complete = Some(witness);
        self.completed.insert(name.to_owned());
        self.entries.push(ExtensionBundleEntry {
            name: name.to_owned(),
            source_version: report.source_version,
            files_written,
            logical_entries: report.storage.logical_entries,
        });
        Ok(())
    }

    fn check_custody(&self, cooperative: bool) -> Result<()> {
        let mut seen = BTreeSet::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("non-UTF8 bundle child"))?;
            let child = self
                .created
                .get(&name)
                .context("unexpected extension bundle child")?;
            ensure!(
                entry.file_type()?.is_dir()
                    && seen.insert(name)
                    && file_identity(&open_parent_guard(&entry.path())?)? == child.identity,
                "extension bundle child changed before publication"
            );
            if let Some(expected) = &child.complete {
                ensure!(
                    &seal_tree(&entry.path(), None, cooperative)? == expected,
                    "completed extension source tree changed before publication"
                );
                continue;
            }
            // A renderer's own partial files may be cleaned after an error,
            // but a link or special file is never an admitted source asset.
            let mut directories = vec![entry.path()];
            while let Some(directory) = directories.pop() {
                for child in fs::read_dir(&directory)? {
                    let child = child?;
                    let kind = child.file_type()?;
                    crate::infobase::export_commands::validate_unlinked_path(&child.path())?;
                    ensure!(
                        kind.is_file() || kind.is_dir(),
                        "unclassified bundle output entry"
                    );
                    if kind.is_dir() {
                        directories.try_reserve(1)?;
                        directories.push(child.path());
                    }
                }
            }
        }
        ensure!(
            seen.iter().eq(self.created.keys()),
            "extension bundle child census differs"
        );
        Ok(())
    }

    fn finish(self) -> Result<Vec<ExtensionBundleEntry>> {
        let expected = self.expected.context("extension bundle has no inventory")?;
        ensure!(self.completed == expected, "extension bundle is incomplete");
        Ok(self.entries)
    }
}

pub(crate) fn write_bundle(
    output: &Path,
    producer: impl FnOnce(&mut BundleWriter) -> Result<()>,
) -> Result<ExtensionBundleReport> {
    let output = std::path::absolute(output)?;
    let extensions = atomic_output(
        &output,
        || Ok(()),
        |(), payload| {
            let mut writer = BundleWriter {
                root: payload.to_owned(),
                expected: None,
                created: BTreeMap::new(),
                completed: BTreeSet::new(),
                entries: Vec::new(),
            };
            let produced = producer(&mut writer);
            writer
                .check_custody(produced.is_ok())
                .context(UnboundBundleTree)?;
            produced?;
            writer.finish()
        },
    )?;
    Ok(ExtensionBundleReport {
        output_dir: output,
        extensions,
    })
}

pub(super) fn run(mut request: super::parse::ExportAllExtensionsRequest) -> i32 {
    use super::{Operation, read_requested_password, sql_server_name};
    use crate::{
        infobase::{ConnectionRequest, PlatformNeed, resolve_connection},
        sql::{SqlExec, SqlOptions},
    };

    const OPERATION: Operation = Operation {
        command: "infobase config export all-extensions",
        title: "Экспорт всех расширений конфигурации в XML",
        ended: "завершен",
    };
    OPERATION.start();
    if let Err(message) = read_requested_password(&mut request.common) {
        return OPERATION.fail_with(&message, None);
    }
    if let Some(threads) = request.threads {
        crate::parallel::request_workers(threads);
    }
    let result = (|| -> Result<ExtensionBundleReport> {
        let common = &request.common;
        let server = common.db_server.as_deref().map(sql_server_name);
        let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
        let config = resolve_connection(ConnectionRequest {
            settings: common.settings.as_deref(),
            native_config: common.native_config.as_deref(),
            format: None,
            platform: common.platform,
            source_version: common.source_version,
            db_path: common.db_path.as_deref(),
            dbms: common.dbms.as_deref(),
            db_server: server.as_deref(),
            db_name: common.db_name.as_deref(),
            db_user: common.db_user.as_deref(),
            db_pwd: common.db_pwd.as_deref(),
            db_pwd_env: password_env,
            // Each extension's dialect is observed in its own held CAS image;
            // never probe an empty main configuration in a second snapshot.
            need: PlatformNeed::Given,
        })?;
        let requested = config
            .xml_version_given
            .then(|| config.legacy_source_version())
            .transpose()?;
        if let Some(path) = &config.file_infobase {
            return crate::file_extension_export::export_all(path, &request.path, requested);
        }
        if let Some(target) = config.postgres()? {
            return super::postgres_extension_export::export_all(&target, &request.path, requested);
        }
        crate::infobase::ensure_mssql(&config.dbms)?;
        let sql = SqlExec::from_options(SqlOptions {
            sqlcmd: None,
            bcp: None,
            server: &config.db_server,
            user: config.db_user.as_deref(),
            password: config.db_pwd.as_deref(),
            password_env,
            trust_server_certificate: common.trust_server_certificate,
        })?;
        super::mssql_extension_bundle::export_all(&sql, &config.db_name, &request.path, requested)
    })();
    match result {
        Ok(report) => OPERATION.succeed(None, &report),
        Err(error) => OPERATION.fail_with(&format!("{error:#}"), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_names_refuse_cross_platform_aliases() {
        for unsafe_name in [
            "", ".", "..", "a:b", "a/b", "a\\b", "a.", "a ", "CON.txt", "LPT¹", "a\n", "NUL .txt",
            "A*B",
        ] {
            assert!(validate_name(unsafe_name).is_err(), "{unsafe_name:?}");
        }
        for name in ["Patch", "Расширение_Проверка", "A.b"] {
            assert!(validate_name(name).is_ok(), "{name:?}");
        }
    }

    #[test]
    fn bundle_publication_requires_complete_inventory_and_preserves_destination() {
        let scratch = crate::test_scratch::TestScratch::new("extension-bundle-output");
        let output = scratch.join("bundle");
        assert!(write_bundle(&output, |writer| writer.register_names(["A", "a"])).is_err());
        assert!(!output.exists());
        assert!(write_bundle(&output, |writer| writer.register_names(["One", "Two"])).is_err());
        assert!(!output.exists());
        let result = write_bundle(&output, |writer| {
            writer.register_names([])?;
            Ok(())
        })
        .unwrap();
        assert!(result.extensions.is_empty());
        assert!(fs::read_dir(&output).unwrap().next().is_none());
        assert!(
            write_bundle(&output, |writer| {
                writer.register_names([])?;
                anyhow::bail!("late snapshot failure")
            })
            .is_err()
        );
        assert!(fs::read_dir(&output).unwrap().next().is_none());
        fs::write(output.join("sentinel"), b"keep").unwrap();
        let called = std::cell::Cell::new(false);
        assert!(
            write_bundle(&output, |_| {
                called.set(true);
                Ok(())
            })
            .is_err()
        );
        assert!(!called.get());
        assert_eq!(fs::read(output.join("sentinel")).unwrap(), b"keep");
    }

    #[test]
    fn bundle_late_failure_creates_no_missing_output_parents() {
        let scratch = crate::test_scratch::TestScratch::new("extension-bundle-parent");
        let parent = scratch.join("nested");
        let output = parent.join("deeper").join("bundle");
        assert!(
            write_bundle(&output, |writer| {
                writer.register_names(["One"])?;
                anyhow::bail!("late database failure")
            })
            .is_err()
        );
        assert!(!parent.exists());
        assert!(write_bundle(&output, |writer| writer.register_names([])).is_ok());
        assert!(output.is_dir());
    }

    #[test]
    fn bundle_does_not_collect_an_unbound_stage_child() {
        let scratch = crate::test_scratch::TestScratch::new("extension-bundle-custody");
        let output = scratch.join("bundle");
        let mut unexpected = None;
        let error = write_bundle(&output, |writer| {
            writer.register_names([])?;
            let child = writer.root.join("unexpected");
            fs::create_dir(&child)?;
            let sentinel = child.join("sentinel");
            fs::write(&sentinel, b"keep unknown data")?;
            unexpected = Some(sentinel);
            Ok(())
        })
        .unwrap_err();
        assert!(error.downcast_ref::<UnboundBundleTree>().is_some());
        assert!(!output.exists());
        assert_eq!(fs::read(unexpected.unwrap()).unwrap(), b"keep unknown data");
    }

    #[test]
    fn bundle_seal_detects_extra_missing_and_changed_nested_source() {
        let scratch = crate::test_scratch::TestScratch::new("extension-bundle-tree-seal");
        let root = scratch.join("source");
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("Roles")).unwrap();
        fs::write(root.join("Configuration.xml"), b"root").unwrap();
        fs::write(root.join("Roles").join("Role.xml"), b"role").unwrap();
        let expected = BTreeSet::from([
            PathBuf::from("Configuration.xml"),
            PathBuf::from("Roles").join("Role.xml"),
        ]);
        let seal = seal_tree(&root, Some(&expected), true).unwrap();
        assert_eq!(seal_tree(&root, Some(&expected), true).unwrap(), seal);
        fs::write(root.join("Roles").join("Role.xml"), b"edit").unwrap();
        assert_ne!(seal_tree(&root, Some(&expected), true).unwrap(), seal);
        fs::write(root.join("unexpected"), b"unknown").unwrap();
        assert!(seal_tree(&root, Some(&expected), true).is_err());
        fs::remove_file(root.join("unexpected")).unwrap();
        fs::remove_file(root.join("Roles").join("Role.xml")).unwrap();
        assert!(seal_tree(&root, Some(&expected), true).is_err());
    }
}
