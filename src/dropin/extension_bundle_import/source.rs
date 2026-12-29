//! Complete source custody. A selected candidate is always built from checked
//! bytes, not an unchecked second open of a path used for admission.
use super::{Archive, Version};
use crate::{
    dropin::{
        extension_bundle::validate_name,
        extension_output::{TreeWitness, seal_tree, verify_tree},
    },
    infobase::export_commands::validate_unlinked_path,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use ibcmd_cf::archive::decode_packed_archive_with_policy;
use ibcmd_core::{
    artifact::StorageProfileId, limits::ResourceLimits, source_policy::SourceOperationPolicy,
    storage::StorageBuildError,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub(super) struct SourceBundle {
    pub(super) selected: Option<String>,
    pub(super) root: PathBuf,
    pub(super) names: BTreeSet<String>,
    pub(super) version: Option<Version>,
    witness: TreeWitness,
    _guard: File,
}

fn names(root: &Path) -> Result<BTreeSet<String>> {
    let mut result = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for entry in fs::read_dir(root)? {
        crate::cancel::check()?;
        let entry = entry?;
        validate_unlinked_path(&entry.path())?;
        ensure!(
            entry.file_type()?.is_dir(),
            "bundle root may contain only extension directories"
        );
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("non-UTF8 extension directory name"))?;
        validate_name(&name)?;
        ensure!(
            folded.insert(name.to_lowercase()) && result.insert(name),
            "ambiguous extension bundle child name"
        );
    }
    Ok(result)
}

fn tree_version(path: &Path) -> Result<Version> {
    let xml = ibcmd_xml::XmlReader::from_slice(&fs::read(path)?)?;
    let root = xml.root();
    ensure!(
        root.name().raw() == "MetaDataObject",
        "invalid extension source root"
    );
    let mut versions = root.attributes().iter().filter_map(|attribute| {
        if let ibcmd_xml::AttributeKind::Ordinary(key) = attribute.kind()
            && key.prefix().is_none()
            && key.local() == "version"
        {
            Some(attribute.value())
        } else {
            None
        }
    });
    let version = versions.next().context("missing extension XML dialect")?;
    ensure!(
        versions.next().is_none(),
        "ambiguous extension source dialect"
    );
    match version {
        "2.20" => Ok(Version::V2_20),
        "2.21" => Ok(Version::V2_21),
        _ => anyhow::bail!("unclassified extension XML dialect"),
    }
}

impl SourceBundle {
    pub(super) fn open(path: &Path) -> Result<Self> {
        Self::open_xml(path, None)
    }

    pub(super) fn open_xml(path: &Path, selected: Option<String>) -> Result<Self> {
        let root = std::path::absolute(path)?;
        validate_unlinked_path(&root)?;
        let guard = open_parent_guard(&root)?;
        ensure!(
            guard.metadata()?.is_dir(),
            "extension bundle is not a directory"
        );
        let names = match &selected {
            Some(name) => BTreeSet::from([name.clone()]),
            None => names(&root)?,
        };
        let witness = seal_tree(&root, None, true)?;
        // Preflight every path, including otherwise ignored editor/dot entries.
        // No symlink, hidden path, alias or unclassified empty subtree is admitted.
        witness.require_complete_source_paths()?;
        let mut version = None;
        for name in &names {
            let dir = if selected.is_some() {
                &root
            } else {
                &root.join(name)
            };
            let child = tree_version(&dir.join("Configuration.xml"))?;
            ensure!(
                version.is_none_or(|prior| prior == child),
                "mixed extension XML dialects"
            );
            version = Some(child);
        }
        let source = Self {
            selected,
            root,
            names,
            version,
            witness,
            _guard: guard,
        };
        source.verify()?;
        Ok(source)
    }

    pub(super) fn verify(&self) -> Result<()> {
        ensure!(
            self.selected.is_some() || names(&self.root)? == self.names,
            "extension bundle child census changed"
        );
        verify_tree(&self.root, &self.witness, true)
    }

    pub(super) fn copy_child(&self, name: &str, destination: &Path) -> Result<()> {
        ensure!(
            self.names.contains(name),
            "extension source child is not admitted"
        );
        let child = if self.selected.is_some() { "" } else { name };
        self.witness
            .copy_source_child(&self.root, Path::new(child), destination)?;
        ensure!(
            Some(tree_version(&destination.join("Configuration.xml"))?) == self.version,
            "copied extension source dialect differs from preflight"
        );
        Ok(())
    }
}

/// Held byte identity for an ordinary packed archive, independent of its
/// configuration or extension kind.
pub(in crate::dropin) struct SourceArchive {
    pub(super) path: PathBuf,
    _parent: File,
    identity: FileIdentity,
    file: File,
    digest: [u8; 32],
    len: u64,
}

pub(in crate::dropin) type SourceCfe = SourceArchive;

fn open_archive(path: &Path) -> Result<File> {
    validate_unlinked_path(path)?;
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "archive source is not an ordinary file"
    );
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let file = options.open(path)?;
    ensure!(file.metadata()?.is_file(), "archive source changed kind");
    Ok(file)
}

fn digest(file: &mut File) -> Result<([u8; 32], u64)> {
    file.seek(SeekFrom::Start(0))?;
    let mut hasher = Sha256::new();
    let mut len = 0u64;
    let mut bytes = [0u8; 65536];
    loop {
        crate::cancel::check()?;
        let n = file.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        len = len
            .checked_add(u64::try_from(n)?)
            .context("source archive length overflow")?;
        hasher.update(&bytes[..n]);
    }
    file.seek(SeekFrom::Start(0))?;
    Ok((hasher.finalize().into(), len))
}

impl SourceArchive {
    pub(in crate::dropin) fn open(path: &Path) -> Result<Self> {
        let path = std::path::absolute(path)?;
        let parent = open_parent_guard(path.parent().context("archive source parent absent")?)?;
        let mut file = open_archive(&path)?;
        let identity = file_identity(&file)?;
        let (digest, len) = digest(&mut file)?;
        let source = Self {
            path,
            _parent: parent,
            identity,
            file,
            digest,
            len,
        };
        source.verify()?;
        Ok(source)
    }

    pub(in crate::dropin) fn verify(&self) -> Result<()> {
        ensure!(
            file_identity(&open_parent_guard(
                self.path.parent().context("archive source parent absent")?
            )?)? == file_identity(&self._parent)?,
            "archive source parent changed"
        );
        ensure!(
            file_identity(&open_archive(&self.path)?)? == self.identity
                && file_identity(&self.file)? == self.identity,
            "archive source identity changed"
        );
        ensure!(
            digest(&mut self.file.try_clone()?)? == (self.digest, self.len),
            "archive source bytes changed"
        );
        Ok(())
    }

    pub(super) fn decode(&mut self) -> Result<Archive> {
        self.decode_requested(None)
    }

    pub(in crate::dropin) fn decode_requested(
        &mut self,
        requested: Option<Version>,
    ) -> Result<Archive> {
        let archive = self.decode_packed_profile(
            StorageProfileId::parse("storage:cfe-bundle-stage")?,
            0,
            SourceOperationPolicy::Source,
        )?;
        ensure!(
            crate::extension::is_extension(&archive),
            "source is not an extension CFE"
        );
        let (_, _, entries) = archive.into_parts();
        Archive::admit_requested(
            entries.into_iter().map(|entry| entry.into_parts()),
            requested,
        )
    }

    pub(in crate::dropin) fn decode_packed_profile(
        &mut self,
        profile: StorageProfileId,
        budget_floor: u64,
        policy: SourceOperationPolicy,
    ) -> Result<ibcmd_cf::archive::PackedCfArchive> {
        // Decode a bound byte snapshot; an input writer cannot supply a
        // transient different archive and restore the original preimage later.
        let bytes = self.read_bound_bytes()?;
        let archive = decode_packed_archive_with_policy(
            std::io::Cursor::new(bytes),
            ResourceLimits::for_input_bytes(self.len.max(budget_floor)),
            profile,
            policy,
            &mut || {
                crate::cancel::check()
                    .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
            },
        )?;
        self.verify()?;
        Ok(archive)
    }

    /// The exact bytes admitted at preflight. The standalone package writer
    /// retains this verified archive, not a second unbound open of its path.
    pub(in crate::dropin) fn read_bound_bytes(&mut self) -> Result<Vec<u8>> {
        self.verify()?;
        self.file.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(usize::try_from(self.len)?)?;
        let mut hasher = Sha256::new();
        let mut block = [0u8; 65536];
        loop {
            crate::cancel::check()?;
            let count = self.file.read(&mut block)?;
            if count == 0 {
                break;
            }
            let completed = bytes
                .len()
                .checked_add(count)
                .context("source archive length overflow")?;
            ensure!(
                u64::try_from(completed)? <= self.len,
                "source archive grew after preflight"
            );
            bytes.try_reserve(count)?;
            bytes.extend_from_slice(&block[..count]);
            hasher.update(&block[..count]);
        }
        ensure!(
            u64::try_from(bytes.len())? == self.len
                && <[u8; 32]>::from(hasher.finalize()) == self.digest,
            "source archive read differs from preflight"
        );
        Ok(bytes)
    }
}
