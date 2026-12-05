//! One standalone contextual CFE load. The caller owns a private process;
//! there are no database arguments, process launches or platform probes here.
//! Bind the read-only inputs and publish only the fully verified candidate.

use super::{LoadError, LoadReport, load_onto_base_inner, source_policy_check};
use crate::{
    legacy_version::InfobaseConfigSourceVersion,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use ibcmd_core::{path_policy::is_portable_path_component, source_policy::SourceOperationPolicy};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

fn ordinary(path: &Path, directory: bool) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let redirected = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let redirected = false;
    ensure!(
        !redirected
            && !metadata.file_type().is_symlink()
            && if directory {
                metadata.is_dir()
            } else {
                metadata.is_file()
            },
        "unbound CFE worker path {}",
        path.display()
    );
    Ok(())
}

pub(super) fn directory_identity(path: &Path) -> Result<FileIdentity> {
    ordinary(path, true)?;
    let guard = open_parent_guard(path)?;
    ordinary(path, true)?;
    file_identity(&guard)
}

pub(super) fn remove_owned_export_dir(path: &Path, identity: &FileIdentity) -> Result<()> {
    ensure!(
        &directory_identity(path)? == identity,
        "owned CFE export root changed"
    );
    for entry in walkdir::WalkDir::new(path).follow_links(false) {
        let entry = entry?;
        ordinary(entry.path(), entry.file_type().is_dir())?;
    }
    ensure!(
        &directory_identity(path)? == identity,
        "owned CFE export root changed before cleanup"
    );
    fs::remove_dir_all(path)?;
    absent(path).context("owned CFE export cleanup incomplete")
}

fn regular_file(path: &Path) -> Result<File> {
    ordinary(path, false)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Do not share write/delete while hashing. The producer is not ours.
        options.custom_flags(0x00200000).share_mode(1);
    }
    let file = options.open(path)?;
    ensure!(
        file.metadata()?.is_file(),
        "CFE worker input is no longer regular"
    );
    ordinary(path, false)?;
    Ok(file)
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct FileStamp {
    identity: FileIdentity,
    modified: SystemTime,
    bytes: u64,
    pub(super) digest: [u8; 32],
}

pub(super) fn stamp(path: &Path) -> Result<FileStamp> {
    let mut file = regular_file(path)?;
    let initial = file.metadata()?;
    let identity = file_identity(&file)?;
    let modified = initial.modified()?;
    let bytes = initial.len();
    let mut observed = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    let mut hash = Sha256::new();
    loop {
        source_policy_check()?;
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        observed = observed
            .checked_add(read as u64)
            .context("CFE input byte count overflow")?;
        ensure!(observed <= bytes, "CFE worker input grew while read");
        hash.update(&buffer[..read]);
    }
    let current = regular_file(path)?;
    ensure!(
        observed == bytes
            && file.metadata()?.len() == bytes
            && file.metadata()?.modified()? == modified
            && current.metadata()?.len() == bytes
            && current.metadata()?.modified()? == modified
            && file_identity(&current)? == identity,
        "CFE worker input changed while read: {}",
        path.display()
    );
    Ok(FileStamp {
        identity,
        modified,
        bytes,
        digest: hash.finalize().into(),
    })
}

/// Walk every selected component, fail closed on redirects or aliasing.
/// Authored source comparison excludes its known operational top-level
/// directories; the parent bundle custody mode includes every path.
fn walk_tree(
    root: &Path,
    whole_tree: bool,
    mut visit: impl FnMut(&Path, String, bool) -> Result<()>,
) -> Result<()> {
    ordinary(root, true)?;
    let canonical = fs::canonicalize(root)?;
    let mut folded = BTreeSet::new();
    let mut walk = walkdir::WalkDir::new(&canonical)
        .follow_links(false)
        .into_iter();
    while let Some(entry) = walk.next() {
        source_policy_check()?;
        let entry = entry?;
        let path = entry.path();
        let directory = entry.file_type().is_dir();
        ordinary(path, directory)?;
        let relative = path.strip_prefix(&canonical)?;
        if entry.depth() == 0 {
            visit(path, String::new(), true)?;
            continue;
        }
        let name = entry
            .file_name()
            .to_str()
            .context("non-UTF8 CFE source name")?;
        if !whole_tree && name.starts_with('.') {
            ensure!(
                entry.depth() == 1
                    && matches!(name, ".git" | ".vscode" | ".idea" | ".ibcmd" | ".complete"),
                "unclassified hidden CFE source component {name}"
            );
            if directory {
                walk.skip_current_dir();
            }
            continue;
        }
        ensure!(
            is_portable_path_component(name),
            "nonportable CFE source component {name}"
        );
        let relative = relative
            .to_str()
            .context("non-UTF8 CFE source path")?
            .replace('\\', "/");
        ensure!(
            folded.insert(relative.to_lowercase()),
            "aliased CFE source path {relative}"
        );
        visit(path, relative, directory)?;
    }
    Ok(())
}

pub(super) fn checked_file_paths(root: &Path) -> Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    walk_tree(root, false, |_, name, directory| {
        if !directory {
            out.insert(name);
        }
        Ok(())
    })?;
    Ok(out)
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct TreeStamp {
    directories: BTreeMap<String, FileIdentity>,
    files: BTreeMap<String, FileStamp>,
}

/// Complete parent-side bundle custody, including directories, file IDs and
/// bytes of every ordinary path (even nonmetadata operational paths).
pub(crate) fn tree_stamp(root: &Path) -> Result<TreeStamp> {
    tree_stamp_with_mode(root, true)
}

fn authored_tree_stamp(root: &Path) -> Result<TreeStamp> {
    tree_stamp_with_mode(root, false)
}

fn tree_stamp_with_mode(root: &Path, whole_tree: bool) -> Result<TreeStamp> {
    let mut tree = TreeStamp {
        directories: BTreeMap::new(),
        files: BTreeMap::new(),
    };
    walk_tree(root, whole_tree, |path, name, directory| {
        if directory {
            tree.directories.insert(name, directory_identity(path)?);
        } else {
            tree.files.insert(name, stamp(path)?);
        }
        Ok(())
    })?;
    Ok(tree)
}

fn absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => anyhow::bail!("CFE destination already exists: {}", path.display()),
    }
}

struct OutputStage {
    parent: PathBuf,
    parent_identity: FileIdentity,
    _parent_guard: File,
    dir: PathBuf,
    dir_identity: FileIdentity,
    candidate: PathBuf,
    final_path: PathBuf,
    candidate_stamp: Option<FileStamp>,
    cleanup_attempted: bool,
    committed: bool,
}

impl OutputStage {
    fn new(output: &Path) -> Result<Self> {
        let absolute = std::path::absolute(output)?;
        let requested_parent = absolute.parent().context("CFE output parent")?;
        ordinary(requested_parent, true)?;
        let parent = fs::canonicalize(requested_parent)?;
        let parent_guard = open_parent_guard(&parent)?;
        let parent_identity = file_identity(&parent_guard)?;
        let final_path = parent.join(absolute.file_name().context("CFE output filename")?);
        absent(&final_path)?;
        let dir = parent.join(format!(".ibcmd-cfe-worker-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir)?;
        let dir_identity = directory_identity(&dir)?;
        let candidate = dir.join("candidate.cfe");
        Ok(Self {
            parent,
            parent_identity,
            _parent_guard: parent_guard,
            dir,
            dir_identity,
            candidate,
            final_path,
            candidate_stamp: None,
            cleanup_attempted: false,
            committed: false,
        })
    }
    fn guard(&self) -> Result<()> {
        ensure!(
            directory_identity(&self.parent)? == self.parent_identity
                && directory_identity(&self.dir)? == self.dir_identity,
            "CFE worker output directory custody changed"
        );
        Ok(())
    }
    fn publish(&mut self, output: &Path) -> Result<()> {
        self.publish_with_postcheck(output, |stage| {
            stage.guard()?;
            ensure!(
                stage.candidate_stamp.as_ref() == Some(&stamp(&stage.final_path)?),
                "published CFE changed at commit"
            );
            Ok(())
        })
    }
    fn publish_with_postcheck(
        &mut self,
        output: &Path,
        postcheck: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        self.guard()?;
        ensure!(
            fs::canonicalize(
                std::path::absolute(output)?
                    .parent()
                    .context("CFE output parent")?
            )? == self.parent,
            "requested CFE output parent changed"
        );
        ensure!(
            self.candidate_stamp.as_ref() == Some(&stamp(&self.candidate)?),
            "verified CFE candidate changed"
        );
        let entries = fs::read_dir(&self.dir)?.collect::<std::io::Result<Vec<_>>>()?;
        ensure!(
            entries.len() == 1 && entries[0].path() == self.candidate,
            "CFE worker has unclassified scratch, refusing publication: {}",
            self.dir.display()
        );
        absent(&self.final_path)?;
        source_policy_check()?;
        fs::hard_link(&self.candidate, &self.final_path)
            .context("publish verified CFE without overwrite")?;
        self.committed = true;
        postcheck(self).with_context(|| {
            format!(
                "CFE already published at {}; postcommit custody obstruction, scratch {}",
                self.final_path.display(),
                self.dir.display()
            )
        })
    }
    fn cleanup(&mut self) -> Result<()> {
        self.cleanup_attempted = true;
        self.guard()?;
        let candidate_exists = match fs::symlink_metadata(&self.candidate) {
            Ok(_) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(error.into()),
        };
        if candidate_exists {
            let candidate = self
                .candidate_stamp
                .as_ref()
                .context("unverified CFE candidate retained")?;
            self.guard()?;
            ensure!(
                &stamp(&self.candidate)? == candidate,
                "CFE worker scratch identity changed"
            );
            fs::remove_file(&self.candidate)?;
            absent(&self.candidate).context("CFE worker candidate cleanup incomplete")?;
        }
        ensure!(
            fs::read_dir(&self.dir)?.next().is_none(),
            "unclassified CFE worker scratch retained at {}",
            self.dir.display()
        );
        fs::remove_dir(&self.dir)?;
        absent(&self.dir).context("CFE worker scratch cleanup incomplete")
    }
}

impl Drop for OutputStage {
    fn drop(&mut self) {
        if !self.cleanup_attempted {
            let _ = self.cleanup();
        }
    }
}

pub(super) fn load(
    edited: &Path,
    base: &Path,
    output: &Path,
    version: InfobaseConfigSourceVersion,
    main_source: &Path,
) -> std::result::Result<LoadReport, LoadError> {
    use crate::extension::base_context;
    base_context::require_separate_destination(main_source, output)?;
    let before_main = authored_tree_stamp(main_source)?;
    let main = base_context::read(main_source, version)?;
    super::load_cfe_source_with_reference_index(edited, base, output, version, &main, || {
        ensure!(
            authored_tree_stamp(main_source)? == before_main,
            "CFE main reference source changed during compilation"
        );
        Ok(())
    })
}

pub(super) fn load_with_index(
    edited: &Path,
    base: &Path,
    output: &Path,
    version: InfobaseConfigSourceVersion,
    main: &crate::mssql_dump::extension::ResolvedIndexes,
    allow_noop: bool,
    verify_context: impl FnOnce() -> Result<()>,
) -> std::result::Result<LoadReport, LoadError> {
    use crate::extension::base_context;
    if super::base_kind::contextual_cfe_policy(base, version)? != SourceOperationPolicy::Source {
        return Err(anyhow::anyhow!(
            "reference-index CFE worker requires an admitted modern profile"
        )
        .into());
    }
    base_context::require_separate_destination(edited, output)?;
    let before_edited = authored_tree_stamp(edited)?;
    let before_base = stamp(base)?;
    let mut stage = OutputStage::new(output)?;
    let result = (|| {
        let result = load_onto_base_inner(
            edited,
            base,
            &stage.candidate,
            version,
            SourceOperationPolicy::Source,
            true,
            Some(main),
            Some(&stage.dir),
        );
        if result.is_ok() {
            stage.guard()?;
            stage.candidate_stamp = Some(stamp(&stage.candidate)?);
        }
        // No-op and refusals also require a stable source context/preimage.
        if authored_tree_stamp(edited)? != before_edited || stamp(base)? != before_base {
            return Err(anyhow::anyhow!("CFE worker input changed during compilation").into());
        }
        verify_context()?;
        if allow_noop && matches!(&result, Err(LoadError::NoChanges)) {
            // The private worker reports an exact no-op only after both
            // input stamps and the context are rechecked. It does not create
            // or link a second CFE; the parent retains its locked original.
            stage.guard()?;
            absent(&stage.candidate)?;
            return Ok(LoadReport {
                base_export: "unchanged",
                modules: 0,
                forms: 0,
                applied: Vec::new(),
                compiled_objects: Vec::new(),
                removed_objects: Vec::new(),
                warnings: Vec::new(),
            });
        }
        let report = result?;
        stage.publish(output)?;
        Ok(report)
    })();
    let cleanup = stage.cleanup();
    match (result, cleanup) {
        (result, Ok(())) => result,
        (Ok(_), Err(error)) => Err(error
            .context(if stage.committed {
                format!(
                    "CFE already published at {}; postcommit scratch cleanup obstruction at {}",
                    stage.final_path.display(),
                    stage.dir.display()
                )
            } else {
                "verified CFE worker scratch cleanup".to_owned()
            })
            .into()),
        (Err(original), Err(error)) => {
            Err(anyhow::anyhow!("{original}; CFE worker scratch retained: {error:#}").into())
        }
    }
}

#[cfg(test)]
mod wire_custody_tests {
    use super::*;

    #[test]
    fn complete_tree_stamp_includes_operational_file_bytes() {
        let work = crate::test_scratch::TestScratch::new("whole-cfe-tree");
        fs::create_dir(work.join(".git")).unwrap();
        let file = work.join(".git").join("config");
        fs::write(&file, b"original").unwrap();
        let before = tree_stamp(&work).unwrap();
        fs::write(&file, b"modified").unwrap();
        assert_ne!(tree_stamp(&work).unwrap(), before);
    }

    #[test]
    fn publication_reports_committed_path_on_postcommit_obstruction() {
        let work = crate::test_scratch::TestScratch::new("cfe-wire-postcommit");
        let final_path = work.join("published.cfe");
        let mut stage = OutputStage::new(&final_path).unwrap();
        fs::write(&stage.candidate, b"verified fixture").unwrap();
        stage.candidate_stamp = Some(stamp(&stage.candidate).unwrap());
        let error = stage
            .publish_with_postcheck(&final_path, |_| {
                anyhow::bail!("test postcommit obstruction")
            })
            .unwrap_err();
        assert!(stage.committed && final_path.exists());
        let message = format!("{error:#}");
        assert!(
            message.contains("already published")
                && message.contains("published.cfe")
                && message.contains("test postcommit obstruction")
        );
        stage.cleanup().unwrap();
        assert!(final_path.exists() && !stage.dir.exists());
    }
}
