//! A named extension's optional report must remain outside its verified output.
use super::extension_output::NewParents;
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
    fn separate_report_is_new_and_preserves_a_completed_source_tree() {
        let scratch = crate::test_scratch::TestScratch::new("extension-protected-report");
        let output = scratch.join("out");
        let report = scratch.join("reports/new.json");
        let prepared = ProtectedReport::prepare(&output, &report).unwrap();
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
        let prepared = ProtectedReport::prepare(&output, &raced).unwrap();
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

fn absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => anyhow::bail!("extension export report already exists: {}", path.display()),
    }
}

pub(super) struct ProtectedReport {
    output: PathBuf,
    protected_sources: Vec<PathBuf>,
    report: PathBuf,
    projected: PathBuf,
    ancestor: PathBuf,
    ancestor_identity: FileIdentity,
    _guard: File,
}

impl ProtectedReport {
    pub(super) fn prepare(output: &Path, report: &Path) -> Result<Self> {
        Self::prepare_with_sources(output, report, Vec::new())
    }

    pub(super) fn prepare_with_sources(
        output: &Path,
        report: &Path,
        protected_sources: Vec<PathBuf>,
    ) -> Result<Self> {
        for source in &protected_sources {
            require_disjoint(source, report)?;
        }
        let (output_projected, _) = project(output)?;
        let (projected, ancestor) = project(report)?;
        ensure!(
            !prefix_of(&output_projected, &projected) && !prefix_of(&projected, &output_projected),
            "extension report overlaps the protected output destination"
        );
        // Even a hard-linked outside report could alias an existing source
        // file. A named protected export only creates a new report file.
        absent(&projected)?;
        ensure!(
            ancestor.is_dir(),
            "extension report parent is not a directory"
        );
        let guard = open_parent_guard(&ancestor)?;
        let ancestor_identity = file_identity(&guard)?;
        Ok(Self {
            output: output.to_owned(),
            protected_sources,
            report: report.to_owned(),
            projected,
            ancestor,
            ancestor_identity,
            _guard: guard,
        })
    }

    pub(super) fn verify(&self) -> Result<()> {
        for source in &self.protected_sources {
            require_disjoint(source, &self.report)?;
        }
        let (output, _) = project(&self.output)?;
        let (report, _) = project(&self.report)?;
        ensure!(
            same_path(&report, &self.projected)
                && !prefix_of(&output, &report)
                && !prefix_of(&report, &output),
            "extension export report destination changed or overlaps the source destination"
        );
        ensure!(
            file_identity(&open_parent_guard(&self.ancestor)?)? == self.ancestor_identity,
            "extension export report ancestor changed"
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
        let mut parents = NewParents::create(&self.ancestor, &self.ancestor_identity, parent)?;
        self.verify()?;
        let guard = open_parent_guard(parent)?;
        let identity = file_identity(&guard)?;
        parents.require_owned()?;
        ensure!(
            &identity == parents.final_identity(&self.ancestor_identity),
            "extension export report parent identity changed"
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
        ensure!(
            file_identity(&open_parent_guard(parent)?)? == identity,
            "extension export report parent changed"
        );
        parents.require_owned()?;
        file.write_all(&json)?;
        file.sync_all()?;
        ensure!(
            file_identity(&open_parent_guard(parent)?)? == identity
                && file_identity(&File::open(&self.projected)?)? == file_identity(&file)?,
            "extension export report identity changed"
        );
        parents.require_owned()?;
        parents.retain();
        Ok(())
    }
}
