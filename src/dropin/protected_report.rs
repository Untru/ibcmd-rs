//! Keep reports separate from protected input files and output trees.
use super::extension_output::{ParentChain, ParentPolicy};
use crate::{
    infobase::export_commands::validate_unlinked_path,
    source_oracle::{FileIdentity, file_identity, file_identity_and_links, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
#[cfg(not(unix))]
use std::fs::OpenOptions;
use std::{
    fs::{self, File},
    io::{Seek, Write},
    path::{Component, Path, PathBuf},
};

/// Resolve dot components first, while refusing links in both the original
/// spelling and the normalized path. Canonicalize the deepest existing
/// ancestor so aliases of an existing directory are compared by real path.
fn project(path: &Path) -> Result<(PathBuf, PathBuf)> {
    let requested = std::env::current_dir()?.join(path);
    validate_unlinked_path(&requested)?;
    let absolute = std::path::absolute(path)?;
    let mut normalized = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if normalized.parent().is_some() {
                    normalized.pop();
                }
            }
            Component::Normal(_name) => {
                #[cfg(windows)]
                {
                    let name = _name.to_string_lossy();
                    ensure!(
                        !name.ends_with('.') && !name.ends_with(' ') && !name.contains(':'),
                        "ambiguous extension report or destination path component"
                    );
                }
                normalized.push(part.as_os_str());
            }
            _ => normalized.push(part.as_os_str()),
        }
    }
    validate_unlinked_path(&normalized)?;
    project_from_ancestor(&normalized)
}

fn project_from_ancestor(mut ancestor: &Path) -> Result<(PathBuf, PathBuf)> {
    let mut missing = Vec::new();
    loop {
        match fs::symlink_metadata(ancestor) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push(ancestor.file_name().context("no existing path ancestor")?);
                ancestor = ancestor.parent().context("no existing path ancestor")?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    let canonical = ancestor.canonicalize()?;
    let mut projected = canonical.clone();
    for part in missing.into_iter().rev() {
        projected.push(part);
    }
    Ok((projected, canonical))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_path_to_the_input_directory_cannot_receive_a_report() {
        let scratch = crate::test_scratch::TestScratch::new("import-report-directory");
        let source = scratch.join("src");
        fs::create_dir_all(source.join("Catalogs")).unwrap();
        fs::create_dir(scratch.join("other")).unwrap();
        // Exercise the identity check without requiring a privileged bind mount.
        // Supply a distinct spelling directly at the post-projection boundary.
        let alias = scratch.join("other/../src/Catalogs/new/report.json");
        assert!(!prefix_of(&source.canonicalize().unwrap(), &alias));
        let error = check_report_paths(&alias, &[source]).unwrap_err();
        assert!(error.to_string().contains("report overlaps"));
    }

    #[test]
    fn a_second_name_of_the_input_archive_is_not_a_reusable_receipt() {
        let scratch = crate::test_scratch::TestScratch::new("import-report-archive");
        let source = scratch.join("input.zip");
        let alias = scratch.join("report.json");
        fs::write(&source, b"source").unwrap();
        fs::hard_link(&source, &alias).unwrap();

        assert!(ProtectedReport::replace_input_report(&source, &alias).is_err());
        assert_eq!(fs::read(&alias).unwrap(), b"source");
    }

    #[test]
    fn report_refresh_keeps_the_existing_file_and_its_access_policy() {
        let scratch = crate::test_scratch::TestScratch::new("report-access");
        let path = scratch.join("report.json");
        fs::write(&path, b"previous").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        }
        let previous = File::open(&path).unwrap();
        let pending =
            ProtectedReport::replace_input_report(&scratch.join("source"), &path).unwrap();
        pending.write_json(&1).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"1");
        assert_eq!(
            file_identity(&File::open(&path).unwrap()).unwrap(),
            file_identity(&previous).unwrap()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o640
            );
        }
    }

    #[test]
    fn report_refresh_refuses_a_hard_link_added_after_preparation() {
        let scratch = crate::test_scratch::TestScratch::new("report-new-link");
        let path = scratch.join("report.json");
        let alias = scratch.join("alias");
        fs::write(&path, b"previous").unwrap();
        let pending =
            ProtectedReport::replace_input_report(&scratch.join("source"), &path).unwrap();
        fs::hard_link(&path, &alias).unwrap();

        assert!(pending.write_json(&1).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"previous");
        assert_eq!(fs::read(&alias).unwrap(), b"previous");
    }

    #[cfg(unix)]
    #[test]
    fn report_refresh_checks_input_links_again_before_truncating() {
        let scratch = crate::test_scratch::TestScratch::new("report-late-link");
        let source = scratch.join("src");
        fs::create_dir(&source).unwrap();
        let report = scratch.join("report.json");
        fs::write(&report, b"previous").unwrap();
        let pending = ProtectedReport::replace_input_report(&source, &report).unwrap();
        std::os::unix::fs::symlink(&report, source.join("Configuration.xml")).unwrap();

        assert!(pending.write_json(&1).is_err());
        assert_eq!(fs::read(&report).unwrap(), b"previous");
    }

    #[test]
    fn report_refresh_refuses_a_changed_destination() {
        let scratch = crate::test_scratch::TestScratch::new("import-report-replaced");
        let report = scratch.join("report.json");
        let preserved = scratch.join("previous.json");
        fs::write(&report, b"previous").unwrap();
        let pending =
            ProtectedReport::replace_input_report(&scratch.join("source"), &report).unwrap();
        fs::rename(&report, &preserved).unwrap();
        fs::write(&report, b"other writer").unwrap();

        let error = pending.write_json(&1).unwrap_err();
        assert!(error.to_string().contains("report destination changed"));
        assert_eq!(fs::read(&report).unwrap(), b"other writer");
        assert_eq!(fs::read(&preserved).unwrap(), b"previous");
        assert_eq!(fs::read_dir(&*scratch).unwrap().count(), 2);
    }

    #[test]
    fn prepared_reports_can_share_a_new_parent() {
        let scratch = crate::test_scratch::TestScratch::new("extension-shared-reports");
        let source = scratch.join("source");
        fs::create_dir(&source).unwrap();
        let first_path = scratch.join("reports/new/first.json");
        let second_path = scratch.join("reports/new/second.json");
        let first = ProtectedReport::prepare(&first_path, vec![source.clone()]).unwrap();
        let second = ProtectedReport::prepare(&second_path, vec![source]).unwrap();

        first.write_json(&1).unwrap();
        second.write_json(&2).unwrap();

        assert_eq!(fs::read(first_path).unwrap(), b"1");
        assert_eq!(fs::read(second_path).unwrap(), b"2");
    }

    #[test]
    fn separate_report_is_new_and_preserves_a_completed_source_tree() {
        let scratch = crate::test_scratch::TestScratch::new("extension-protected-report");
        let output = scratch.join("out");
        let report = scratch.join("reports/new.json");
        let prepared = ProtectedReport::prepare(&report, vec![output.clone()]).unwrap();
        fs::create_dir(&output).unwrap();
        let descriptor = output.join("Configuration.xml");
        fs::write(&descriptor, b"source").unwrap();
        prepared
            .write_json(&serde_json::json!({"ok": true}))
            .unwrap();
        assert_eq!(fs::read(&descriptor).unwrap(), b"source");
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&report).unwrap()).unwrap()["ok"],
            true
        );

        let raced = scratch.join("reports/raced.json");
        let prepared = ProtectedReport::prepare(&raced, vec![output]).unwrap();
        fs::write(&raced, b"foreign").unwrap();
        assert!(
            prepared
                .write_json(&serde_json::json!({"ok": true}))
                .is_err()
        );
        assert_eq!(fs::read(&raced).unwrap(), b"foreign");
    }
}

fn component_equal(left: Component<'_>, right: Component<'_>) -> bool {
    #[cfg(windows)]
    {
        left.as_os_str().to_string_lossy().to_uppercase()
            == right.as_os_str().to_string_lossy().to_uppercase()
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn prefix_of(parent: &Path, child: &Path) -> bool {
    let mut child = child.components();
    parent
        .components()
        .all(|part| child.next().is_some_and(|next| component_equal(part, next)))
}

fn same_path(left: &Path, right: &Path) -> bool {
    prefix_of(left, right) && prefix_of(right, left)
}

pub(super) fn require_disjoint(left: &Path, right: &Path) -> Result<()> {
    let (left, _) = project(left)?;
    let (right, _) = project(right)?;
    ensure!(
        !prefix_of(&left, &right) && !prefix_of(&right, &left),
        "source and package/report destinations overlap"
    );
    Ok(())
}

pub(super) fn require_scratch_outside(source: &Path, scratch: &Path) -> Result<()> {
    let (source, _) = project(source)?;
    let (scratch, _) = project(scratch)?;
    ensure!(
        !prefix_of(&source, &scratch),
        "scratch is inside the source tree"
    );
    Ok(())
}

// A bind mount can give one input tree two distinct canonical paths. Compare
// the input with each existing component, including the receipt itself for
// a ZIP or CF. Do not require read access to list ancestor directories.
fn aliases_input(report: &Path, protected: &Path) -> Result<bool> {
    #[cfg(unix)]
    fn identity(path: &Path) -> Result<(u64, u64)> {
        use std::os::unix::fs::MetadataExt;
        let metadata = fs::metadata(path)?;
        Ok((metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    fn identity(path: &Path) -> Result<FileIdentity> {
        let mut options = OpenOptions::new();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
            options
                .access_mode(0)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        }
        file_identity(&options.open(path)?)
    }

    if !protected.try_exists()? {
        return Ok(false);
    }
    let input = identity(protected)?;
    for path in report.ancestors() {
        if path.try_exists()? && identity(path)? == input {
            return Ok(true);
        }
    }
    Ok(false)
}

// A report reached through links in the source tree can have only one
// hard link. Follow directory links even outside the current selection.
// WalkDir detects cycles and refuses an incomplete traversal.
fn check_linked_inputs(source: &Path, report: &Path) -> Result<()> {
    if !source.is_dir() {
        return Ok(());
    }
    #[cfg(unix)]
    let report_inode = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(report)?.ino()
    };
    for entry in walkdir::WalkDir::new(source)
        .follow_links(true)
        .min_depth(1)
    {
        let entry = entry.context("cannot check linked inputs before reusing a report")?;
        #[cfg(windows)]
        let linked = entry.path_is_symlink() || crate::source_oracle::is_reparse_point(&entry)?;
        #[cfg(unix)]
        let linked = {
            // A bind-mounted subdirectory may expose the same file under
            // another name. Filter by d_ino before checking device and inode.
            use walkdir::DirEntryExt;
            entry.path_is_symlink() || entry.ino() == report_inode
        };
        #[cfg(not(any(unix, windows)))]
        let linked = entry.path_is_symlink();
        ensure!(
            !linked || !aliases_input(report, entry.path())?,
            "configuration report overlaps a linked input"
        );
    }
    Ok(())
}

fn check_report_paths(projected: &Path, paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        let (protected, _) = project(path)?;
        ensure!(
            !prefix_of(&protected, projected)
                && !prefix_of(projected, &protected)
                && !aliases_input(projected, &protected)?,
            "configuration or extension report overlaps a protected input or output destination"
        );
    }
    Ok(())
}

fn absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => anyhow::bail!(
            "configuration or extension report already exists: {}",
            path.display()
        ),
    }
}

pub(super) struct ProtectedReport {
    protected_paths: Vec<PathBuf>,
    report: PathBuf,
    projected: PathBuf,
    ancestor: PathBuf,
    ancestor_identity: FileIdentity,
    existing: Option<File>,
    _guard: File,
}

impl ProtectedReport {
    // A selected file can cross several linked directories. Resolve its
    // existing prefix even when --partial will skip a missing leaf.
    pub(super) fn check_selected_input(&self, input: &Path) -> Result<()> {
        let (target, _) = project_from_ancestor(input)?;
        ensure!(
            !same_path(&self.projected, &target) && !aliases_input(&self.projected, &target)?,
            "configuration report overlaps a selected input"
        );
        Ok(())
    }

    pub(super) fn replace_input_report(source: &Path, report: &Path) -> Result<Self> {
        Self::bind(report, vec![source.to_owned()], true)
    }

    pub(super) fn prepare_with_sources(
        output: &Path,
        report: &Path,
        mut protected_sources: Vec<PathBuf>,
    ) -> Result<Self> {
        protected_sources.push(output.to_owned());
        Self::prepare(report, protected_sources)
    }

    pub(super) fn prepare(report: &Path, protected_paths: Vec<PathBuf>) -> Result<Self> {
        Self::bind(report, protected_paths, false)
    }

    fn bind(report: &Path, protected_paths: Vec<PathBuf>, reuse: bool) -> Result<Self> {
        let (projected, mut ancestor) = project(report)?;
        check_report_paths(&projected, &protected_paths)?;
        let existing = if reuse {
            // Hold the original file without truncating it. Replacing its
            // directory entry would lose the owner's access policy.
            let file = File::options().write(true).open(&projected)?;
            ensure!(file.metadata()?.is_file(), "expected a regular report file");
            ancestor = projected
                .parent()
                .context("report has no parent")?
                .to_owned();
            Some(file)
        } else {
            absent(&projected)?;
            None
        };
        ensure!(
            ancestor.is_dir(),
            "extension report parent is not a directory"
        );
        let guard = open_parent_guard(&ancestor)?;
        let ancestor_identity = file_identity(&guard)?;
        let pending = Self {
            protected_paths,
            report: report.to_owned(),
            projected,
            ancestor,
            ancestor_identity,
            existing,
            _guard: guard,
        };
        if reuse {
            pending.verify()?;
            pending.check_linked_inputs()?;
        }
        Ok(pending)
    }

    fn check_linked_inputs(&self) -> Result<()> {
        if self.existing.is_some() {
            for source in &self.protected_paths {
                check_linked_inputs(source, &self.projected)?;
            }
        }
        Ok(())
    }

    pub(super) fn verify(&self) -> Result<()> {
        let (report, _) = project(&self.report)?;
        check_report_paths(&report, &self.protected_paths)?;
        ensure!(
            same_path(&report, &self.projected),
            "extension report destination changed"
        );
        ensure!(
            file_identity(&open_parent_guard(&self.ancestor)?)? == self.ancestor_identity,
            "extension report ancestor changed"
        );
        if let Some(file) = &self.existing {
            let (identity, links) = file_identity_and_links(file)?;
            ensure!(links == 1, "report has hard-link aliases");
            ensure!(
                file_identity(&File::options().write(true).open(&self.projected)?)? == identity,
                "report destination changed"
            );
            Ok(())
        } else {
            absent(&self.projected)
        }
    }

    pub(super) fn write_json(&self, value: &impl Serialize) -> Result<()> {
        let json = serde_json::to_vec_pretty(value)?;
        self.check_linked_inputs()?;
        self.verify()?;
        if let Some(mut file) = self.existing.as_ref() {
            file.rewind()?;
            file.set_len(0)?;
            file.write_all(&json)?;
            file.sync_all()?;
            return self.verify();
        }
        let parent = self
            .projected
            .parent()
            .context("extension report has no parent")?;
        let mut parents = ParentChain::create(
            &self.ancestor,
            &self.ancestor_identity,
            parent,
            ParentPolicy::SharedReport,
        )?;
        self.verify()?;
        let guard = open_parent_guard(parent)?;
        let identity = file_identity(&guard)?;
        parents.require_unchanged()?;
        ensure!(
            &identity == parents.final_identity(&self.ancestor_identity),
            "extension report parent identity changed"
        );
        self.verify()?;
        // Write through the held directory rather than resolving the full
        // path again on Unix. Windows holds a non-delete-sharing parent
        // handle during the exclusive creation and verifies its identity.
        #[cfg(unix)]
        let mut file = {
            use rustix::fs::{Mode, OFlags, openat};
            File::from(openat(
                &guard,
                self.projected
                    .file_name()
                    .context("report filename missing")?,
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::RUSR | Mode::WUSR,
            )?)
        };
        #[cfg(not(unix))]
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.projected)?;
        let owned = file_identity(&file)?;
        ensure!(
            file_identity(&open_parent_guard(parent)?)? == identity,
            "report parent changed"
        );
        parents.require_unchanged()?;
        file.write_all(&json)?;
        file.sync_all()?;
        drop(file);
        ensure!(
            file_identity(&open_parent_guard(parent)?)? == identity
                && file_identity(&File::open(&self.projected)?)? == owned,
            "report identity changed"
        );
        parents.require_unchanged()?;
        parents.retain();
        Ok(())
    }
}
