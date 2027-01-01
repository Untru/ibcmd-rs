//! Publish a staged CF export without renaming its destination directory.
//! While the receipt is at the root, readers must refuse the index and
//! cleanup must preserve the recovery copies.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_xml::config_dump_info::FILE_NAME as CONFIG_DUMP_INFO;
use ibcmd_xml::source_tree::{
    EXPORT_SCRATCH_PREFIX, INDEX_DIR, OVERWRITE_PENDING, check_overwrite, is_export_scratch,
    rename_directory_new,
};

const RECEIPT: &str = "owner";
const LOCK: &str = "lock";
const TREE: &str = "tree";
const SAVING: &str = "saving";
const OLD: &str = "old";

fn receipt(name: &str) -> String {
    format!(
        "ibcmd-rs cf export 1\n{name}\n\
         During publication, old holds the entire original if present.\n\
         Otherwise tree holds the staged export and saving holds the entries moved so far.\n"
    )
}

/// The open lock distinguishes an abandoned staging tree from a slow writer.
pub struct Overwrite {
    scratch: PathBuf,
    lock: Option<File>,
    cleanup: bool,
}

impl Overwrite {
    /// Stage inside the resolved destination, including a mount point or a
    /// directory link. No write access to its parent is required.
    pub fn prepare(output: &Path) -> Result<Self> {
        let output = fs::canonicalize(output)?;
        Self::clean_abandoned(&output)?;

        let name = format!("{EXPORT_SCRATCH_PREFIX}{}", uuid::Uuid::new_v4());
        let scratch = output.join(&name);
        fs::create_dir(&scratch)?;
        let mut stage = Self {
            scratch,
            lock: None,
            cleanup: true,
        };
        let lock = File::create_new(stage.scratch.join(LOCK))?;
        lock.try_lock()?;
        stage.lock = Some(lock);
        fs::write(stage.scratch.join(RECEIPT), receipt(&name))?;
        Ok(stage)
    }

    /// Run before a possible no-op too. A live lock or missing receipt
    /// leaves the directory intact for the writer or for manual recovery.
    pub fn clean_abandoned(output: &Path) -> Result<()> {
        check_overwrite(output)?;
        if !output.try_exists()? {
            return Ok(());
        }
        for entry in fs::read_dir(output)? {
            let entry = entry?;
            let name = entry.file_name();
            if let Some(name) = name.to_str().filter(|name| is_export_scratch(name)) {
                reap(&entry.path(), name).with_context(|| {
                    format!(
                        "cannot clean export scratch {}, preserve it for inspection",
                        entry.path().display()
                    )
                })?;
            }
        }
        Ok(())
    }

    pub fn tree(&self) -> PathBuf {
        self.scratch.join(TREE)
    }

    /// The caller applies the root and opacity checks first. A non-strict
    /// export may still publish a partial result with failed storage entries.
    pub fn publish(self) -> Result<()> {
        self.publish_with(rename_directory_new)
    }

    fn publish_with(
        mut self,
        mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
    ) -> Result<()> {
        let output = self.scratch.parent().context("missing output directory")?;
        let saving = self.scratch.join(SAVING);
        fs::create_dir(&saving)?;
        let owner = self.scratch.join(RECEIPT);
        let pending = output.join(OVERWRITE_PENDING);
        let mut moves = vec![(owner.clone(), pending.clone())];
        // While old entries move, tree is whole. While new entries move, old
        // is whole. Walking the same list backwards preserves that invariant.
        for name in entries(output, Some(&self.scratch))? {
            moves.push((output.join(&name), saving.join(name)));
        }
        moves.push((saving, self.scratch.join(OLD)));
        let tree = self.tree();
        for name in entries(&tree, None)?.into_iter().rev() {
            moves.push((tree.join(&name), output.join(name)));
        }
        moves.push((pending, owner));

        // No unwinding or failed reverse move may retire the recovery data.
        self.cleanup = false;
        for (index, (from, to)) in moves.iter().enumerate() {
            let result = crate::cancel::check()
                .map_err(anyhow::Error::from)
                .and_then(|()| rename(from, to).map_err(anyhow::Error::from));
            if let Err(error) = result {
                let error = error.context(format!(
                    "cannot move {} to {}",
                    from.display(),
                    to.display()
                ));
                for (original, moved) in moves[..index].iter().rev() {
                    if let Err(reverse) = rename(moved, original) {
                        bail!(
                            "{error:#}. Rollback failed moving {} to {}: {reverse}. \
                             Preserve {} and see {OVERWRITE_PENDING} for recovery",
                            moved.display(),
                            original.display(),
                            self.scratch.display()
                        );
                    }
                }
                self.cleanup = true;
                return Err(error);
            }
        }
        self.remove().with_context(|| {
            format!(
                "export published, could not clean {}",
                self.scratch.display()
            )
        })
    }

    // Keep the receipt until both potentially large subtrees are gone.
    fn remove(&mut self) -> io::Result<()> {
        // Only an empty saving directory is disposable before publication
        // or after a complete rollback.
        if let Err(error) = fs::remove_dir(self.scratch.join(SAVING))
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        for name in [OLD, TREE] {
            if let Err(error) = fs::remove_dir_all(self.scratch.join(name))
                && error.kind() != io::ErrorKind::NotFound
            {
                return Err(error);
            }
        }
        if let Err(error) = fs::remove_file(self.scratch.join(RECEIPT))
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        drop(self.lock.take());
        if let Err(error) = fs::remove_file(self.scratch.join(LOCK))
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        fs::remove_dir(&self.scratch)
    }
}

impl Drop for Overwrite {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = self.remove();
        }
    }
}

// Withdraw the index and inventory first and publish them last. A second
// scratch directory that appeared during conversion is never an old output.
fn entries(dir: &Path, scratch: Option<&Path>) -> Result<Vec<std::ffi::OsString>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if scratch.is_some_and(|path| entry.path() == path) {
            continue;
        }
        let name = entry.file_name();
        ensure!(
            name != OVERWRITE_PENDING && !name.to_string_lossy().starts_with(EXPORT_SCRATCH_PREFIX),
            "unexpected export entry {}, preserve it for inspection",
            entry.path().display()
        );
        names.push(name);
    }
    names.sort_by_key(|name| match name.to_str() {
        Some(INDEX_DIR) => 0,
        Some(CONFIG_DUMP_INFO) => 1,
        _ => 2,
    });
    Ok(names)
}

fn plain(path: &Path, directory: bool) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(metadata.file_attributes() & 0x400 == 0, "reparse point");
    }
    let expected = if directory {
        metadata.is_dir()
    } else {
        metadata.is_file()
    };
    ensure!(expected, "unexpected type of {}", path.display());
    Ok(())
}

fn reap(path: &Path, name: &str) -> Result<()> {
    plain(path, true)?;
    let lock_path = path.join(LOCK);
    plain(&lock_path, false)?;
    let lock = File::options().read(true).write(true).open(lock_path)?;
    lock.try_lock().context("export scratch is busy")?;
    ensure!(
        lock.metadata()?.len() == 0,
        "unexpected scratch lock contents"
    );
    let owner = path.join(RECEIPT);
    plain(&owner, false)?;
    let expected = receipt(name);
    ensure!(
        fs::metadata(&owner)?.len() == expected.len() as u64
            && fs::read(&owner)? == expected.as_bytes(),
        "invalid export receipt"
    );
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        match entry.file_name().to_str() {
            Some(RECEIPT | LOCK) => {}
            Some(TREE | OLD | SAVING) => plain(&entry.path(), true)?,
            _ => bail!("unexpected scratch entry {}", entry.path().display()),
        }
    }
    Overwrite {
        scratch: path.to_owned(),
        lock: Some(lock),
        cleanup: false,
    }
    .remove()?;
    Ok(())
}

#[cfg(test)]
mod tests;
