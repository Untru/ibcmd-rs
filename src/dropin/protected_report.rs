//! Keep reports separate from protected input files and output trees.
use super::extension_output::{ParentChain, ParentPolicy};
use crate::{
    infobase::export_commands::validate_unlinked_path,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
#[cfg(not(unix))]
use std::fs::OpenOptions;
use std::{
    fs::{self, File},
    io::Write,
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
    let mut ancestor = normalized.as_path();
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
    fn replacement_preserves_a_changed_destination_and_discards_its_pending_receipt() {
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
        assert!(!pending.projected.exists());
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

/// Ordinary imports can reuse a report path. Replace its directory entry
/// instead of truncating an inode that may also be linked from the input.
struct Replacement {
    target: PathBuf,
    identity: FileIdentity,
}

impl Replacement {
    fn verify(&self, paths: &[PathBuf]) -> Result<()> {
        let (path, _) = project(&self.target)?;
        check_report_paths(&path, paths)?;
        ensure!(
            same_path(&path, &self.target) && file_identity(&File::open(&path)?)? == self.identity,
            "report destination changed"
        );
        Ok(())
    }
}

pub(super) struct ProtectedReport {
    protected_paths: Vec<PathBuf>,
    report: PathBuf,
    projected: PathBuf,
    ancestor: PathBuf,
    ancestor_identity: FileIdentity,
    replacement: Option<Replacement>,
    _guard: File,
}

impl ProtectedReport {
    pub(super) fn replace_input_report(source: &Path, report: &Path) -> Result<Self> {
        let (target, _) = project(report)?;
        let paths = vec![source.to_owned()];
        check_report_paths(&target, &paths)?;
        let file = File::open(&target)?;
        ensure!(file.metadata()?.is_file(), "expected a regular report file");
        let identity = file_identity(&file)?;
        let temporary = target.with_file_name(format!(".report-{}.tmp", uuid::Uuid::new_v4()));
        let mut pending = Self::prepare(&temporary, paths)?;
        pending.replacement = Some(Replacement { target, identity });
        Ok(pending)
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
        let (projected, ancestor) = project(report)?;
        check_report_paths(&projected, &protected_paths)?;
        // Even a hard-linked outside report could alias an existing source
        // file. Protected operations only create a new report file.
        absent(&projected)?;
        ensure!(
            ancestor.is_dir(),
            "extension report parent is not a directory"
        );
        let guard = open_parent_guard(&ancestor)?;
        let ancestor_identity = file_identity(&guard)?;
        Ok(Self {
            protected_paths,
            report: report.to_owned(),
            projected,
            ancestor,
            ancestor_identity,
            replacement: None,
            _guard: guard,
        })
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
        absent(&self.projected)
    }

    pub(super) fn write_json(&self, value: &impl Serialize) -> Result<()> {
        let json = serde_json::to_vec_pretty(value)?;
        self.verify()?;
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
        let publish = || -> Result<()> {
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
            if let Some(previous) = &self.replacement {
                previous.verify(&self.protected_paths)?;
                fs::rename(&self.projected, &previous.target)?;
            }
            Ok(())
        };
        if let Err(error) = publish() {
            if self.replacement.is_some()
                && file_identity(&open_parent_guard(parent)?)? == identity
                && file_identity(&File::open(&self.projected)?)? == owned
            {
                fs::remove_file(&self.projected)?;
            }
            return Err(error);
        }
        parents.retain();
        Ok(())
    }
}
