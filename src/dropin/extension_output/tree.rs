//! Complete staged source-tree witness for every extension exporter.
use super::UnboundOutputTree;
use crate::{
    mssql_dump::StorageImageSourceExportReport,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
struct FileWitness {
    identity: FileIdentity,
    len: u64,
    digest: [u8; 32],
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TreeWitness {
    directories: BTreeMap<PathBuf, FileIdentity>,
    files: BTreeMap<PathBuf, FileWitness>,
}

/// Complete ordinary source input, compiled only from a bound private copy.
pub(in crate::dropin) struct SourceTree {
    pub(in crate::dropin) root: PathBuf,
    pub(in crate::dropin) witness: TreeWitness,
    ignore_git: bool,
    external: Option<ExternalSelection>,
}

struct ExternalSelection {
    xml: PathBuf,
    companion: PathBuf,
}

impl SourceTree {
    pub(in crate::dropin) fn open(path: &Path) -> Result<Self> {
        Self::open_with_git_policy(path, false)
    }

    /// An ordinary configuration may be the root of a user's Git worktree.
    /// Root Git control files are not configuration assets or compiler inputs.
    pub(in crate::dropin) fn open_ordinary(path: &Path) -> Result<Self> {
        Self::open_with_git_policy(path, true)
    }

    fn open_with_git_policy(path: &Path, ignore_git: bool) -> Result<Self> {
        let root = std::path::absolute(path)?;
        crate::infobase::export_commands::validate_unlinked_path(&root)?;
        let witness = seal_tree_with_git_policy(&root, None, true, ignore_git)?;
        witness.require_complete_source_paths()?;
        Ok(Self {
            root,
            witness,
            ignore_git,
            external: None,
        })
    }

    /// Native external import names a root XML, not its whole containing
    /// directory. Only that file and its same-name companion tree constitute
    /// the authored package; unrelated siblings are never read or copied.
    pub(in crate::dropin) fn open_external(path: &Path) -> Result<Self> {
        let path = std::path::absolute(path)?;
        crate::infobase::export_commands::validate_unlinked_path(&path)?;
        ensure!(
            fs::symlink_metadata(&path)?.is_file()
                && path.extension().is_some_and(|extension| extension == "xml"),
            "external package import requires an explicit root XML file"
        );
        let root = path
            .parent()
            .context("external root parent absent")?
            .to_owned();
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .context("non-UTF8 external root name")?;
        ensure!(
            crate::external::header::is_object_name(name),
            "invalid external root filename"
        );
        let external = ExternalSelection {
            xml: PathBuf::from(path.file_name().context("external root filename absent")?),
            companion: PathBuf::from(name),
        };
        let witness = seal_tree_scoped(&root, None, true, false, Some(&external))?;
        witness.require_complete_source_paths()?;
        ensure!(
            witness.files.contains_key(&external.xml),
            "selected external root was not sealed"
        );
        Ok(Self {
            root,
            witness,
            ignore_git: false,
            external: Some(external),
        })
    }

    pub(in crate::dropin) fn external_paths(&self) -> Result<[PathBuf; 2]> {
        let external = self
            .external
            .as_ref()
            .context("source is not a selected external package")?;
        Ok([
            self.root.join(&external.xml),
            self.root.join(&external.companion),
        ])
    }

    pub(in crate::dropin) fn copy(&self, dest: &Path) -> Result<()> {
        self.witness
            .copy_source_child(&self.root, Path::new(""), dest)
    }

    pub(in crate::dropin) fn verify(&self) -> Result<()> {
        let actual = seal_tree_scoped(
            &self.root,
            None,
            true,
            self.ignore_git,
            self.external.as_ref(),
        )
        .map_err(|error| error.context(UnboundOutputTree))?;
        ensure!(actual == self.witness, UnboundOutputTree);
        Ok(())
    }
}

impl TreeWitness {
    pub(in crate::dropin) fn file_digests(&self) -> BTreeMap<PathBuf, (u64, [u8; 32])> {
        self.files
            .iter()
            .map(|(path, file)| (path.clone(), (file.len, file.digest)))
            .collect()
    }

    /// Import is the complete ordinary source directory, not a selective
    /// editor/VCS walk which can silently ignore dot paths and empty subtrees.
    pub(in crate::dropin) fn require_complete_source_paths(&self) -> Result<()> {
        let mut folded = BTreeSet::new();
        let mut expected_dirs = BTreeSet::from([PathBuf::new()]);
        for (path, is_file) in self
            .directories
            .keys()
            .map(|p| (p, false))
            .chain(self.files.keys().map(|p| (p, true)))
        {
            crate::cancel::check()?;
            if path.as_os_str().is_empty() {
                continue;
            }
            let mut parts = Vec::new();
            for component in path.components() {
                let std::path::Component::Normal(part) = component else {
                    anyhow::bail!("unclassified source path")
                };
                let part = part.to_str().context("non-UTF8 source path")?;
                ensure!(
                    !part.starts_with('.'),
                    "hidden source path is not ordinary metadata"
                );
                super::super::extension_bundle::validate_name(part)?;
                parts.push(part.to_lowercase());
            }
            ensure!(folded.insert(parts.join("/")), "case-colliding source path");
            if is_file {
                expected_dirs.extend(path.ancestors().skip(1).map(Path::to_owned));
            }
        }
        ensure!(
            self.directories.keys().eq(expected_dirs.iter()),
            "unclassified empty source subtree"
        );
        Ok(())
    }

    /// Copy one child only from the exact bytes/identities sealed at input
    /// census. A transient writer cannot substitute content during compilation
    /// even if it restores the original tree before the final recheck.
    pub(in crate::dropin) fn copy_source_child(
        &self,
        root: &Path,
        child: &Path,
        destination: &Path,
    ) -> Result<()> {
        ensure!(
            self.directories.contains_key(child),
            "source child was not sealed"
        );
        fs::create_dir(destination)?;
        for (relative, identity) in self
            .directories
            .iter()
            .filter(|(p, _)| p.starts_with(child))
        {
            let source = root.join(relative);
            ensure!(
                directory_identity_for_copy(&source)? == *identity,
                "source directory identity changed"
            );
            let path = relative.strip_prefix(child)?;
            if !path.as_os_str().is_empty() {
                fs::create_dir(destination.join(path))?;
            }
        }
        for (relative, expected) in self.files.iter().filter(|(p, _)| p.starts_with(child)) {
            crate::cancel::check()?;
            let path = root.join(relative);
            crate::infobase::export_commands::validate_unlinked_path(&path)?;
            let mut held = open_parent_guard(&path)?;
            ensure!(
                held.metadata()?.is_file() && file_identity(&held)? == expected.identity,
                "source file identity changed"
            );
            let output = destination.join(relative.strip_prefix(child)?);
            let mut output = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(output)?;
            let mut digest = Sha256::new();
            let mut buffer = [0u8; 65536];
            let mut len = 0u64;
            loop {
                crate::cancel::check()?;
                let count = held.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                len = len
                    .checked_add(u64::try_from(count)?)
                    .context("source size overflow")?;
                ensure!(len <= expected.len, "source copy exceeds admitted size");
                digest.update(&buffer[..count]);
                output.write_all(&buffer[..count])?;
            }
            ensure!(
                len == expected.len
                    && <[u8; 32]>::from(digest.finalize()) == expected.digest
                    && file_identity(&open_parent_guard(&path)?)? == expected.identity,
                "source copy differs from its admitted bytes"
            );
        }
        Ok(())
    }
}

fn directory_identity_for_copy(path: &Path) -> Result<FileIdentity> {
    crate::infobase::export_commands::validate_unlinked_path(path)?;
    let held = open_parent_guard(path)?;
    ensure!(held.metadata()?.is_dir(), "source path changed kind");
    file_identity(&held)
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

pub(crate) fn seal_tree(
    root: &Path,
    expected: Option<&BTreeSet<PathBuf>>,
    cooperative: bool,
) -> Result<TreeWitness> {
    seal_tree_with_git_policy(root, expected, cooperative, false)
}

fn seal_tree_with_git_policy(
    root: &Path,
    expected: Option<&BTreeSet<PathBuf>>,
    cooperative: bool,
    ignore_git: bool,
) -> Result<TreeWitness> {
    seal_tree_scoped(root, expected, cooperative, ignore_git, None)
}

fn seal_tree_scoped(
    root: &Path,
    expected: Option<&BTreeSet<PathBuf>>,
    cooperative: bool,
    ignore_git: bool,
    external: Option<&ExternalSelection>,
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
            if let Some(external) = external
                && directory == root
            {
                let name = entry.file_name();
                if name == external.xml.as_os_str() {
                    ensure!(
                        entry.file_type()?.is_file(),
                        "selected external root changed kind"
                    );
                } else if name == external.companion.as_os_str() {
                    ensure!(
                        entry.file_type()?.is_dir(),
                        "selected external companion is not a directory"
                    );
                } else {
                    // A case-insensitive filesystem can resolve the path
                    // of the expected companion to this differently spelled
                    // sibling. It must not silently disappear from the
                    // complete selected source closure.
                    let folded = name.to_string_lossy().to_lowercase();
                    ensure!(
                        folded != external.xml.to_string_lossy().to_lowercase()
                            && folded != external.companion.to_string_lossy().to_lowercase(),
                        "case-aliased external source path"
                    );
                    continue;
                }
            }
            let kind = entry.file_type()?;
            crate::infobase::export_commands::validate_unlinked_path(&path)?;
            if ignore_git && directory == root {
                let name = entry.file_name();
                if (name == ".git" && (kind.is_file() || kind.is_dir()))
                    || (kind.is_file() && (name == ".gitignore" || name == ".gitattributes"))
                {
                    continue;
                }
            }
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

pub(crate) fn certify_report(
    report: &StorageImageSourceExportReport,
    payload: &Path,
) -> Result<TreeWitness> {
    let expected = report.complete_source_paths()?;
    ensure!(
        expected.contains(Path::new("Configuration.xml"))
            && expected.contains(Path::new("ConfigDumpInfo.xml")),
        "missing root or dump inventory output report"
    );
    seal_tree(payload, Some(expected), true).map_err(|error| error.context(UnboundOutputTree))
}

pub(crate) fn verify_tree(root: &Path, witness: &TreeWitness, cooperative: bool) -> Result<()> {
    let actual =
        seal_tree(root, None, cooperative).map_err(|error| error.context(UnboundOutputTree))?;
    ensure!(&actual == witness, UnboundOutputTree);
    Ok(())
}
