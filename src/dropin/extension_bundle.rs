//! Complete own extension directory bundle output, shared by physical readers.
use super::{
    extension_output::{
        TreeWitness, UnboundOutputTree, atomic_output_verified, certify_report, verify_tree,
    },
    extension_save::ActiveArchive,
};
use crate::{
    mssql_dump::extension::BaseIndexProvider,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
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

/// The backend must register its complete inventory before rendering a child.
/// The callback returns only after its protected read has completed.
pub(crate) struct BundleWriter {
    root: PathBuf,
    expected: Option<BTreeSet<String>>,
    created: BTreeMap<String, ChildWitness>,
    completed: BTreeSet<String>,
    entries: Vec<ExtensionBundleEntry>,
}

struct ChildWitness {
    identity: FileIdentity,
    complete: Option<TreeWitness>,
}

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

    pub(crate) fn write_archive(
        &mut self,
        name: &str,
        archive: ActiveArchive,
        base: BaseIndexProvider,
        source_profile: &'static str,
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
        let report = crate::mssql_dump::extension::export_active_extension_rows_to_source(
            archive.rows,
            &child,
            archive.version,
            base,
            source_profile,
        )?;
        ensure!(
            file_identity(&open_parent_guard(&child)?)? == identity,
            "extension bundle child identity changed"
        );
        let witness = certify_report(&report, &child)?;
        let files_written = report.files_written;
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
            crate::infobase::export_commands::validate_unlinked_path(&entry.path())?;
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
                verify_tree(&entry.path(), expected, cooperative)?;
                continue;
            }
            // Without the complete renderer report, the identity of the
            // directory is known but the ownership of its contents is not.
            ensure!(
                fs::read_dir(entry.path())?.next().transpose()?.is_none(),
                "incomplete extension source has unbound contents"
            );
        }
        ensure!(
            seen.iter().eq(self.created.keys()),
            "extension bundle child census differs"
        );
        Ok(())
    }

    fn finish(self) -> Result<Self> {
        let expected = self
            .expected
            .as_ref()
            .context("extension bundle has no inventory")?;
        ensure!(
            &self.completed == expected,
            "extension bundle is incomplete"
        );
        Ok(self)
    }
}

pub(crate) fn write_bundle(
    output: &Path,
    producer: impl FnOnce(&mut BundleWriter) -> Result<()>,
) -> Result<ExtensionBundleReport> {
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none()
            && std::env::var_os("IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT").is_none(),
        "protected extension export cannot use research row overrides"
    );
    let reported = std::path::absolute(output)?;
    let completed = atomic_output_verified(
        output,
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
                .context(UnboundOutputTree)?;
            produced?;
            writer.finish()
        },
        |writer| writer.check_custody(true).context(UnboundOutputTree),
    )?;
    Ok(ExtensionBundleReport {
        output_dir: reported,
        extensions: completed.entries,
    })
}

pub(super) fn run(mut request: super::parse::ExportAllExtensionsRequest) -> i32 {
    use super::{Operation, OutputReport, read_requested_password};
    use crate::infobase::{ConnectionRequest, PlatformNeed, resolve_connection};

    const OPERATION: Operation = Operation {
        command: "infobase config export all-extensions",
        title: "Экспорт всех расширений конфигурации в XML",
        ended: "завершен",
    };
    let report = match OutputReport::prepare(
        &request.path,
        request.common.report.as_deref(),
        true,
    ) {
        Ok(report) => report,
        Err(error) => return OPERATION.fail_with(&format!("{error:#}"), None),
    };
    OPERATION.start();
    if let Err(message) = read_requested_password(&mut request.common) {
        return report.fail(OPERATION, &message);
    }
    if let Some(threads) = request.threads {
        crate::parallel::request_workers(threads);
    }
    let result = (|| -> Result<ExtensionBundleReport> {
        let common = &request.common;
        let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
        let config = resolve_connection(ConnectionRequest {
            settings: common.settings.as_deref(),
            native_config: common.native_config.as_deref(),
            format: None,
            platform: common.platform,
            source_version: common.source_version,
            db_path: common.db_path.as_deref(),
            dbms: common.dbms.as_deref(),
            db_server: common.db_server.as_deref(),
            db_name: common.db_name.as_deref(),
            db_user: common.db_user.as_deref(),
            db_pwd: common.db_pwd.as_deref(),
            db_pwd_env: password_env,
            // Each extension's dialect is observed in its own held CAS image;
            // never probe an empty main configuration in a second snapshot.
            need: PlatformNeed::HeldExtensionExport,
        })?;
        let requested = config
            .xml_version_given
            .then(|| config.legacy_source_version())
            .transpose()?;
        crate::mssql_dump::model_export::set_quiet_summaries(
            std::env::var_os("IBCMD_RS_VERBOSE").is_none_or(|value| value != "1"),
        );
        if let Some(path) = &config.file_infobase {
            return crate::file_extension_export::export_all(path, &request.path, requested);
        }
        if let Some(target) = config.postgres()? {
            return super::extension_save::export_all_pg(&target, &request.path, requested);
        }
        crate::infobase::ensure_mssql(&config.dbms)?;
        super::extension_save::export_all_mssql(common, &config, &request.path, requested)
    })();
    match result {
        Ok(value) => report.succeed(OPERATION, &value),
        Err(error) => report.fail(OPERATION, &format!("{error:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dropin::extension_output::seal_tree;

    #[test]
    fn bundle_names_refuse_cross_platform_aliases() {
        let _engine = ibcmd_cancel::engine();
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
        let _engine = ibcmd_cancel::engine();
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
        let _engine = ibcmd_cancel::engine();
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
        let _engine = ibcmd_cancel::engine();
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
        assert!(error.downcast_ref::<UnboundOutputTree>().is_some());
        assert!(!output.exists());
        assert_eq!(fs::read(unexpected.unwrap()).unwrap(), b"keep unknown data");
    }

    #[test]
    fn bundle_seal_detects_extra_missing_and_changed_nested_source() {
        let _engine = ibcmd_cancel::engine();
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
