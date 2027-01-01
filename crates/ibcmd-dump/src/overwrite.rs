//! Publish a staged CF export without renaming its destination directory.
//! While the receipt is at the root, readers must refuse the index and
//! cleanup must preserve the recovery copies.

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use crate::mssql_dump::ExportLock;
use anyhow::{Context, Result, bail, ensure};
use ibcmd_xml::config_dump_info::FILE_NAME as CONFIG_DUMP_INFO;
use ibcmd_xml::source_tree::{
    EXPORT_SCRATCH_PREFIX, INDEX_DIR, OVERWRITE_PENDING, OVERWRITE_RECOVERY, check_overwrite,
    is_export_scratch, rename_directory_new,
};

const RECEIPT: &str = "owner";
const LOCK: &str = "lock";
const TREE: &str = "tree";
const SAVING: &str = "saving";
const OLD: &str = "old";

/// Windows scanners can briefly hold a directory after its files are written.
/// Retry only access/sharing failures, keeping other errors immediate.
pub fn retry_rename(mut rename: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for attempt in 0..10 {
        match rename() {
            Ok(()) => return Ok(()),
            Err(error)
                if cfg!(windows)
                    && matches!(error.raw_os_error(), Some(5 | 32 | 33))
                    && attempt < 9 =>
            {
                std::thread::sleep(std::time::Duration::from_millis(50 * (attempt + 1)));
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!()
}

fn receipt(name: &str, recovery: &str) -> String {
    format!(
        "ibcmd-rs cf export 1\n{name}\n\
         During publication, old holds the entire original if present.\n\
         Otherwise tree holds the staged export and saving holds the entries moved so far.\n{recovery}"
    )
}

/// The open lock distinguishes an abandoned staging tree from a slow writer.
pub struct Overwrite {
    scratch: PathBuf,
    skipped: BTreeSet<OsString>,
    replace: bool,
    lock: Option<File>,
    _destination: Option<ExportLock>,
    cleanup: bool,
}

impl Overwrite {
    /// Stage inside the resolved destination, including a mount point or a
    /// directory link. No write access to its parent is required.
    pub fn prepare(output: &Path) -> Result<Self> {
        Self::prepare_with_lock(output, ExportLock::acquire(output)?)
    }

    #[doc(hidden)]
    pub fn prepare_with_lock(output: &Path, destination: ExportLock) -> Result<Self> {
        destination.check(output)?;
        let mut stage = Self::prepare_locked(&destination)?;
        stage._destination = Some(destination);
        Ok(stage)
    }

    pub(crate) fn prepare_locked(destination: &ExportLock) -> Result<Self> {
        let output = &destination.root;
        let skipped = Self::scan_output(output, true)?;
        Self::prepare_with(output, skipped, true, rename_directory_new)
    }

    /// Keep an otherwise empty destination isolated from skipped scratch.
    /// A plain export must never withdraw another entry, even one added later.
    pub fn prepare_empty(output: &Path, skipped: BTreeSet<OsString>) -> Result<Option<Self>> {
        if skipped.is_empty() {
            return Ok(None);
        }
        let output = fs::canonicalize(output)?;
        ensure!(
            entries(&output, Some(&skipped))?.is_empty(),
            "output directory is not empty: {}. Choose a separate empty directory",
            output.display()
        );
        Self::prepare_with(&output, skipped, false, rename_directory_new).map(Some)
    }

    fn prepare_with(
        output: &Path,
        mut skipped: BTreeSet<OsString>,
        replace: bool,
        mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
    ) -> Result<Self> {
        let name = format!("{EXPORT_SCRATCH_PREFIX}{}", uuid::Uuid::new_v4());
        let scratch = output.join(&name);
        fs::create_dir(&scratch)?;
        skipped.insert(OsString::from(&name));
        let mut stage = Self {
            scratch,
            skipped,
            replace,
            lock: None,
            _destination: None,
            cleanup: true,
        };
        let lock = File::create_new(stage.scratch.join(LOCK))?;
        lock.try_lock()?;
        stage.lock = Some(lock);
        // Exercise both exclusive moves on this filesystem before rendering.
        // Neither probe touches the destination's marker or its old entries.
        let saving = stage.scratch.join(SAVING);
        let tree = stage.tree();
        fs::create_dir(&saving)?;
        retry_rename(|| rename(&saving, &tree))
            .context("cannot stage export: exclusive rename of a directory failed")?;
        let owner = tree.join(RECEIPT);
        fs::write(&owner, receipt(&name, OVERWRITE_RECOVERY))?;
        retry_rename(|| rename(&owner, &stage.scratch.join(RECEIPT)))
            .context("cannot stage export: exclusive rename of a file failed")?;
        Ok(stage)
    }

    /// A live writer blocks even a no-op. Preserve unverified or unremovable
    /// scratch and remember exactly which names preceded this export.
    pub fn clean_abandoned(output: &Path) -> Result<BTreeSet<OsString>> {
        Self::scan_output(output, false)
    }

    fn scan_output(output: &Path, overwrite: bool) -> Result<BTreeSet<OsString>> {
        check_overwrite(output)?;
        let mut skipped = BTreeSet::new();
        if !output.try_exists()? {
            return Ok(skipped);
        }
        for entry in fs::read_dir(output)? {
            let entry = entry?;
            let name = entry.file_name();
            // A stopped single-file publisher can leave a sibling temporary
            // file without a receipt. Its name alone never authorizes removal.
            if overwrite
                && name
                    .to_str()
                    .and_then(|name| name.strip_suffix(".tmp"))
                    .is_some_and(is_export_scratch)
            {
                plain(&entry.path(), false)?;
                eprintln!(
                    "warning: preserving temporary file with unverified ownership: {}",
                    entry.path().display()
                );
                skipped.insert(name);
                continue;
            }
            if let Some(id) = name.to_str().filter(|name| is_export_scratch(name))
                && let Err(error) = reap(&entry.path(), id)
            {
                if matches!(
                    error.downcast_ref::<fs::TryLockError>(),
                    Some(fs::TryLockError::WouldBlock)
                ) {
                    return Err(error)
                        .with_context(|| format!("active export at {}", entry.path().display()));
                }
                eprintln!(
                    "warning: skipping export scratch {}: {error:#}",
                    entry.path().display()
                );
                skipped.insert(name);
            }
        }
        check_overwrite(output)?;
        Ok(skipped)
    }

    pub fn tree(&self) -> PathBuf {
        self.scratch.join(TREE)
    }

    /// Check for previous output without counting the staging tree itself.
    pub fn destination_is_empty(&self) -> Result<bool> {
        let output = self.scratch.parent().context("missing output directory")?;
        Ok(entries(output, Some(&self.skipped))?.is_empty())
    }

    /// A partial export may fill an empty destination. Check the same entries
    /// publication would withdraw, and forbid withdrawal even if files arrive
    /// between this check and publication.
    pub fn restrict_to_empty(&mut self) -> Result<bool> {
        self.replace = false;
        self.destination_is_empty()
    }

    /// The caller applies the root, failed-row and opacity checks first.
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
        for name in entries(output, Some(&self.skipped))? {
            ensure!(
                self.replace,
                "output directory is no longer empty: {}",
                output.display()
            );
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
                .and_then(|()| retry_rename(|| rename(from, to)).map_err(anyhow::Error::from));
            if let Err(error) = result {
                let error = error.context(format!(
                    "cannot move {} to {}",
                    from.display(),
                    to.display()
                ));
                for (original, moved) in moves[..index].iter().rev() {
                    if let Err(reverse) = retry_rename(|| rename(moved, original)) {
                        bail!(
                            "{error:#}. Rollback failed moving {} to {}: {reverse}. \
                             Preserve {} and see {OVERWRITE_PENDING}. {OVERWRITE_RECOVERY}",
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
        if let Err(error) = self.remove() {
            eprintln!(
                "warning: export published, could not clean {}: {error}",
                self.scratch.display()
            );
        }
        Ok(())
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
fn entries(dir: &Path, skipped: Option<&BTreeSet<OsString>>) -> Result<Vec<OsString>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if skipped.is_some_and(|names| names.contains(&name)) {
            continue;
        }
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
    // Accept only the two exact receipts, including the one written before
    // the recovery instructions were appended.
    let size = fs::metadata(&owner)?.len();
    let expected = [OVERWRITE_RECOVERY, ""]
        .map(|recovery| receipt(name, recovery))
        .into_iter()
        .find(|text| text.len() as u64 == size)
        .context("invalid export receipt size")?;
    ensure!(
        fs::read(&owner)? == expected.as_bytes(),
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
        skipped: BTreeSet::new(),
        replace: false,
        lock: Some(lock),
        _destination: None,
        cleanup: false,
    }
    .remove()?;
    Ok(())
}

#[cfg(test)]
mod tests;
