//! Complete own extension directory bundle output, shared by physical readers.
use super::postgres_extension_export::atomic_output;
use crate::{
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::{StorageImageSourceExportReport, extension::BaseIndexProvider},
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use ibcmd_core::storage::StorageImage;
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
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
            })
        });
    ensure!(
        !name.is_empty()
            && name != "."
            && name != ".."
            && name.trim_end_matches([' ', '.']) == name
            && !name.chars().any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
            && !device
            && matches!(Path::new(name).components().next(), Some(std::path::Component::Normal(_)))
            && Path::new(name).components().count() == 1,
        "extension name {name:?} is not a portable directory name"
    );
    Ok(())
}

pub(super) fn render_image(
    image: &StorageImage,
    output: &Path,
    version: Version,
    base: BaseIndexProvider,
) -> Result<StorageImageSourceExportReport> {
    let report = crate::mssql_dump::extension::export_extension_image_to_source(
        image, output, version, Some(base),
    )?;
    ensure!(
        report.storage.failed == 0
            && report.storage.opaque == 0
            && report.storage.supported == report.storage.logical_entries
            && report.storage.entries.len() == report.storage.logical_entries,
        "extension writer is incomplete: {} failed and {} opaque storage rows",
        report.storage.failed, report.storage.opaque
    );
    for required in ["Configuration.xml", "ConfigDumpInfo.xml"] {
        ensure!(
            fs::symlink_metadata(output.join(required))?.file_type().is_file(),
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
    completed: BTreeMap<String, FileIdentity>,
    entries: Vec<ExtensionBundleEntry>,
}

impl BundleWriter {
    pub(crate) fn register_names<'a>(
        &mut self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<()> {
        ensure!(self.expected.is_none(), "extension bundle inventory already registered");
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
        let expected = self.expected.as_ref().context("extension bundle has no inventory")?;
        ensure!(expected.contains(name) && !self.completed.contains_key(name),
            "unregistered or duplicate bundle child {name:?}");
        crate::cancel::check()?;
        let child = self.root.join(name);
        fs::create_dir(&child)?;
        let guard = open_parent_guard(&child)?;
        let identity = file_identity(&guard)?;
        let report = render_image(image, &child, version, base)?;
        ensure!(file_identity(&open_parent_guard(&child)?)? == identity,
            "extension bundle child identity changed");
        self.completed.insert(name.to_owned(), identity);
        self.entries.push(ExtensionBundleEntry {
            name: name.to_owned(),
            source_version: report.source_version,
            files_written: report.files_written,
            logical_entries: report.storage.logical_entries,
        });
        Ok(())
    }

    fn finish(self) -> Result<Vec<ExtensionBundleEntry>> {
        let expected = self.expected.context("extension bundle has no inventory")?;
        ensure!(self.completed.keys().eq(expected.iter()), "extension bundle is incomplete");
        let mut seen = BTreeSet::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| anyhow::anyhow!("non-UTF8 bundle child"))?;
            let identity = self.completed.get(&name).context("unexpected extension bundle child")?;
            ensure!(entry.file_type()?.is_dir() && seen.insert(name)
                && &file_identity(&open_parent_guard(&entry.path())?)? == identity,
                "extension bundle child changed before publication");
        }
        ensure!(seen == expected, "extension bundle child census differs");
        Ok(self.entries)
    }
}

pub(crate) fn write_bundle(
    output: &Path,
    producer: impl FnOnce(&mut BundleWriter) -> Result<()>,
) -> Result<ExtensionBundleReport> {
    let extensions = atomic_output(output, || Ok(()), |(), payload| {
        let mut writer = BundleWriter {
            root: payload.to_owned(),
            expected: None,
            completed: BTreeMap::new(),
            entries: Vec::new(),
        };
        producer(&mut writer)?;
        writer.finish()
    })?;
    Ok(ExtensionBundleReport { output_dir: output.to_owned(), extensions })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_names_refuse_cross_platform_aliases() {
        for unsafe_name in ["", ".", "..", "a:b", "a/b", "a\\b", "a.", "a ", "CON.txt", "LPT¹", "a\n", "NUL .txt", "A*B"] {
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
        }).unwrap();
        assert!(result.extensions.is_empty());
        assert!(fs::read_dir(&output).unwrap().next().is_none());
        assert!(write_bundle(&output, |writer| {
            writer.register_names([])?;
            anyhow::bail!("late snapshot failure")
        }).is_err());
        assert!(fs::read_dir(&output).unwrap().next().is_none());
        fs::write(output.join("sentinel"), b"keep").unwrap();
        let called = std::cell::Cell::new(false);
        assert!(write_bundle(&output, |_| {
            called.set(true);
            Ok(())
        }).is_err());
        assert!(!called.get());
        assert_eq!(fs::read(output.join("sentinel")).unwrap(), b"keep");
    }
}
