//! Common atomic source tree publication for named and bundled extensions.
mod tree;
pub(super) use tree::SourceTree;
pub(crate) use tree::seal_tree;
pub(crate) use tree::{TreeWitness, certify_report, verify_tree};

use crate::{
    infobase::{OutputDirectoryNotEmpty, export_commands::validate_unlinked_path},
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use ibcmd_xml::source_tree::rename_directory_new;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// An unclassified staging tree must be preserved for inspection instead of
/// being recursively removed as owned scratch.
#[derive(Debug)]
pub(crate) struct UnboundOutputTree;
impl std::fmt::Display for UnboundOutputTree {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("extension output staging custody could not be confirmed")
    }
}
impl std::error::Error for UnboundOutputTree {}

/// Only an absent destination or an identified empty ordinary directory may
/// be replaced. A later path collision is handled by the exclusive rename.
fn destination(path: &Path) -> Result<Option<FileIdentity>> {
    validate_unlinked_path(path)?;
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
        Ok(metadata) => {
            ensure!(
                metadata.is_dir(),
                "extension export destination is not a directory: {}",
                path.display()
            );
            if fs::read_dir(path)?.next().transpose()?.is_some() {
                return Err(OutputDirectoryNotEmpty(path.to_owned()).into());
            }
            Ok(Some(file_identity(&open_parent_guard(path)?)?))
        }
    }
}

struct Stage {
    path: PathBuf,
    identity: FileIdentity,
    payload_identity: Option<FileIdentity>,
    // If a changed destination was moved into the stage and restoring it
    // is blocked by another writer, preserve it instead of recursive cleanup.
    preserve: bool,
}

fn directory_identity(path: &Path) -> Result<FileIdentity> {
    validate_unlinked_path(path)?;
    ensure!(
        fs::symlink_metadata(path)?.is_dir(),
        "extension export staging path is not a directory: {}",
        path.display()
    );
    file_identity(&open_parent_guard(path)?)
}

impl Stage {
    fn require_owned(&self) -> Result<()> {
        ensure!(
            directory_identity(&self.path)? == self.identity,
            "extension export staging identity changed"
        );
        Ok(())
    }

    fn require_payload(&self, payload: &Path, identity: &FileIdentity) -> Result<()> {
        self.require_owned()?;
        ensure!(
            payload.parent() == Some(self.path.as_path()),
            "extension export payload left its owned stage"
        );
        ensure!(
            &directory_identity(payload)? == identity,
            "extension export completed payload identity changed"
        );
        Ok(())
    }

    fn create_payload(&mut self) -> Result<(PathBuf, FileIdentity)> {
        self.require_owned()?;
        let payload = self.path.join("payload");
        fs::create_dir(&payload)?;
        let identity = match directory_identity(&payload) {
            Ok(identity) => identity,
            Err(error) => {
                self.preserve = true;
                return Err(error.context(format!(
                    "unbound extension export payload preserved at {}",
                    payload.display()
                )));
            }
        };
        self.payload_identity = Some(identity.clone());
        self.require_payload(&payload, &identity)?;
        Ok((payload, identity))
    }

    /// Never clean a foreign replacement payload or an unexpected sibling.
    fn cleanup_owned(&self) -> Result<()> {
        self.require_owned()?;
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            ensure!(
                entry.file_name() == "payload",
                "unexpected entry in extension export staging directory"
            );
            let identity = self
                .payload_identity
                .as_ref()
                .context("unknown extension export payload ownership")?;
            self.require_payload(&entry.path(), identity)?;
            for descendant in walkdir::WalkDir::new(entry.path()).follow_links(false) {
                let descendant = descendant?;
                validate_unlinked_path(descendant.path())?;
                ensure!(
                    descendant.file_type().is_file() || descendant.file_type().is_dir(),
                    "unclassified staged output entry; preserving stage"
                );
            }
        }
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.preserve {
            if let Err(error) = self
                .cleanup_owned()
                .and_then(|()| Ok(fs::remove_dir_all(&self.path)?))
            {
                eprintln!(
                    "[WARNING] Extension export stage cleanup blocked at {}: {error:#}",
                    self.path.display()
                );
            }
        }
    }
}

/// One private, owned comparison payload. The callback must not publish
/// database state. Its source custody is checked before scratch is released.
pub(super) fn with_private_payload<T>(
    requested: Option<&Path>,
    render: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    let parent = std::path::absolute(
        requested
            .map(Path::to_owned)
            .unwrap_or_else(std::env::temp_dir),
    )?;
    validate_unlinked_path(&parent)?;
    let guard = open_parent_guard(&parent)?;
    ensure!(
        guard.metadata()?.is_dir(),
        "extension scratch parent is not a directory"
    );
    let path = crate::mssql_extension_export::prepare_atomic_staging_root(
        &parent.join("extension-transition"),
    )?;
    let identity = directory_identity(&path)?;
    let mut stage = Stage {
        path,
        identity,
        payload_identity: None,
        preserve: false,
    };
    let (payload, payload_identity) = stage.create_payload()?;
    let stage_guard = open_parent_guard(&stage.path)?;
    let payload_guard = open_parent_guard(&payload)?;
    let result = render(&payload);
    if result
        .as_ref()
        .err()
        .is_some_and(|error| error.downcast_ref::<UnboundOutputTree>().is_some())
    {
        stage.preserve = true;
        return result.context(format!(
            "unbound comparison scratch preserved: {}",
            stage.path.display()
        ));
    }
    if let Err(error) = stage
        .require_payload(&payload, &payload_identity)
        .and_then(|()| stage.cleanup_owned())
    {
        stage.preserve = true;
        return Err(error.context(format!(
            "comparison scratch preserved: {}",
            stage.path.display()
        )));
    }
    drop(payload_guard);
    drop(stage_guard);
    drop(guard);
    let cleanup = stage.cleanup_owned().and_then(|()| {
        fs::remove_dir_all(&stage.path)?;
        ensure!(matches!(fs::symlink_metadata(&stage.path), Err(error) if error.kind() == std::io::ErrorKind::NotFound), "comparison scratch still exists");
        Ok(())
    });
    stage.preserve = true;
    match (result, cleanup) {
        (result, Ok(())) => result,
        (Ok(_), Err(error)) => Err(error.context(format!(
            "comparison scratch cleanup blocked at {}",
            stage.path.display()
        ))),
        (Err(error), Err(cleanup)) => Err(error.context(format!(
            "comparison scratch cleanup blocked at {}: {cleanup:#}",
            stage.path.display()
        ))),
    }
}

/// Bind the actual directory moved to the backup path, or revalidate that
/// bound identity before any rename or cleanup. A link, replacement or
/// missing witness is never eligible for restoration into the output path.
fn bind_saved_backup(
    stage: &Stage,
    backup: &Path,
    expected: &FileIdentity,
) -> Result<FileIdentity> {
    (|| {
        stage.require_owned()?;
        ensure!(
            backup.parent() == Some(stage.path.as_path()),
            "backup left its owned stage"
        );
        let actual = directory_identity(backup)?;
        ensure!(
            &actual == expected,
            "original destination backup identity changed"
        );
        Ok(actual)
    })()
    .with_context(|| {
        format!(
            "original destination restoration or cleanup blocked; backup preserved at {}",
            backup.display()
        )
    })
}

fn restore_saved_backup(
    stage: &mut Stage,
    backup: &Path,
    output: &Path,
    saved: &FileIdentity,
) -> Result<()> {
    stage.preserve = true;
    bind_saved_backup(stage, backup, saved)?;
    rename_directory_new(backup, output).with_context(|| {
        format!(
            "original destination restoration blocked; backup preserved at {}",
            backup.display()
        )
    })?;
    stage.preserve = false;
    Ok(())
}

fn publish(
    stage: &mut Stage,
    payload: &Path,
    payload_identity: &FileIdentity,
    output: &Path,
    expected: Option<FileIdentity>,
) -> Result<()> {
    ensure!(
        destination(output)? == expected,
        "extension export destination changed during export"
    );
    stage.require_payload(payload, payload_identity)?;
    let backup = stage.path.join("previous-empty-output");
    let saved = if let Some(expected) = expected.as_ref() {
        // Move exactly the old directory, then verify its identity and
        // emptiness. Never recursively delete a replaced destination.
        rename_directory_new(output, &backup)?;
        stage.preserve = true;
        // Establish the physical preimage before trying its emptiness. An
        // unbound/link/replaced backup stays at the blocked path even when
        // checking destination() raises an error.
        let saved = bind_saved_backup(stage, &backup, expected)?;
        let verified = destination(&backup).and_then(|actual| {
            ensure!(
                actual.as_ref() == Some(&saved),
                "extension export destination changed before publication"
            );
            Ok(())
        });
        if let Err(error) = verified {
            restore_saved_backup(stage, &backup, output, &saved)?;
            return Err(error);
        }
        Some(saved)
    } else {
        None
    };
    let publication = (|| -> Result<()> {
        if let Some(saved) = saved.as_ref() {
            bind_saved_backup(stage, &backup, saved)?;
            ensure!(
                destination(&backup)?.as_ref() == Some(saved),
                "extension export saved destination changed before publication"
            );
        }
        stage.require_payload(payload, payload_identity)?;
        Ok(rename_directory_new(payload, output)?)
    })();
    if let Err(error) = publication {
        if let Some(saved) = saved.as_ref() {
            restore_saved_backup(stage, &backup, output, saved)?;
        }
        return Err(error);
    }
    // The exclusive rename is the publication point. Never claim a
    // rollback after it; rebind the actual output before retiring the backup.
    if let Err(error) = directory_identity(output).and_then(|actual| {
        ensure!(
            &actual == payload_identity,
            "published output identity changed"
        );
        Ok(())
    }) {
        stage.preserve = true;
        return Err(error.context("extension output was published, but its identity could not be confirmed; recovery data retained"));
    }
    if let Some(saved) = saved.as_ref() {
        // A concurrent addition to the original directory must be retained.
        // Failure to retire it is a post-publication cleanup warning.
        match bind_saved_backup(stage, &backup, saved).and_then(|_| Ok(fs::remove_dir(&backup)?)) {
            Ok(()) => stage.preserve = false,
            Err(error) => eprintln!(
                "[WARNING] Extension output published; original directory preserved at {}: {error:#}",
                backup.display()
            ),
        }
    }
    Ok(())
}

pub(super) enum ParentPolicy {
    Exclusive,
    SharedReport,
}

struct ParentDirectory {
    path: PathBuf,
    identity: FileIdentity,
    created: bool,
}

/// All parents are checked for replacement, but only directories created
/// by this publication may be removed on failure.
pub(super) struct ParentChain {
    directories: Vec<ParentDirectory>,
    keep: bool,
}

impl ParentChain {
    pub(super) fn create(
        nearest: &Path,
        nearest_identity: &FileIdentity,
        parent: &Path,
        policy: ParentPolicy,
    ) -> Result<Self> {
        let mut chain = Self {
            directories: Vec::new(),
            keep: false,
        };
        let mut path = nearest.to_owned();
        for component in parent.strip_prefix(nearest)?.components() {
            let std::path::Component::Normal(component) = component else {
                anyhow::bail!("unclassified extension output parent component");
            };
            ensure!(
                &directory_identity(nearest)? == nearest_identity,
                "extension output ancestor changed while creating parents"
            );
            chain.require_unchanged()?;
            chain.directories.try_reserve(1)?;
            path.push(component);
            // Another report may have created this directory since preflight.
            // Bind its identity just like ours, without claiming ownership.
            let created = match fs::create_dir(&path) {
                Ok(()) => true,
                Err(error)
                    if matches!(policy, ParentPolicy::SharedReport)
                        && error.kind() == std::io::ErrorKind::AlreadyExists =>
                {
                    false
                }
                Err(error) => return Err(error.into()),
            };
            let identity = directory_identity(&path).with_context(|| {
                format!(
                    "unbound extension output parent preserved at {}",
                    path.display()
                )
            })?;
            chain.directories.push(ParentDirectory {
                path: path.clone(),
                identity,
                created,
            });
        }
        Ok(chain)
    }

    pub(super) fn require_unchanged(&self) -> Result<()> {
        for directory in &self.directories {
            ensure!(
                directory_identity(&directory.path)? == directory.identity,
                "extension output parent identity changed"
            );
        }
        Ok(())
    }

    pub(super) fn final_identity<'a>(&'a self, nearest: &'a FileIdentity) -> &'a FileIdentity {
        self.directories
            .last()
            .map(|directory| &directory.identity)
            .unwrap_or(nearest)
    }

    pub(super) fn retain(&mut self) {
        self.keep = true;
    }
}

impl Drop for ParentChain {
    fn drop(&mut self) {
        if !self.keep {
            for directory in self.directories.iter().rev() {
                if directory.created
                    && directory_identity(&directory.path)
                        .is_ok_and(|actual| actual == directory.identity)
                {
                    let _ = fs::remove_dir(&directory.path);
                }
            }
        }
    }
}

pub(crate) fn atomic_output_verified<P, T>(
    output: &Path,
    prepare: impl FnOnce() -> Result<P>,
    render: impl FnOnce(P, &Path) -> Result<T>,
    verify: impl FnOnce(&T) -> Result<()>,
) -> Result<T> {
    validate_unlinked_path(&std::env::current_dir()?.join(output))?;
    let output = std::path::absolute(output)?;
    let output = output.as_path();
    anyhow::ensure!(
        cfg!(any(windows, unix)),
        "protected extension output identity is not supported"
    );
    let expected = destination(output)?;
    let parent = output
        .parent()
        .context("extension export destination has no parent")?;
    let nearest = parent
        .ancestors()
        .find(|path| path.exists())
        .context("extension output has no existing ancestor")?;
    let nearest_guard = open_parent_guard(nearest)?;
    let nearest_identity = file_identity(&nearest_guard)?;
    let prepared = prepare()?;
    ensure!(
        destination(output)? == expected,
        "extension export destination changed while reading database"
    );
    ensure!(
        file_identity(&open_parent_guard(nearest)?)? == nearest_identity,
        "extension export output ancestor identity changed"
    );
    // Build the private payload next to the closest existing ancestor. This
    // avoids creating output parent directories before a late database/codec
    // failure has been ruled out.
    let stage_path = nearest.join(format!(
        ".ibcmd-rs-extension-export-{}",
        uuid::Uuid::new_v4()
    ));
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    builder.create(&stage_path)?;
    let identity = match open_parent_guard(&stage_path).and_then(|file| file_identity(&file)) {
        Ok(identity) => identity,
        Err(error) => {
            // Even an empty directory is not owned until its identity is bound.
            return Err(error.context(format!(
                "unbound extension output stage preserved at {}",
                stage_path.display()
            )));
        }
    };
    let mut stage = Stage {
        identity,
        path: stage_path,
        payload_identity: None,
        preserve: false,
    };
    stage.require_owned()?;
    let (payload, payload_identity) = stage.create_payload()?;
    // On Windows these handles also deny directory replacement during the
    // renderer. Revalidate path identities on all platforms on completion.
    let stage_guard = open_parent_guard(&stage.path)?;
    let payload_guard = open_parent_guard(&payload)?;
    stage.require_payload(&payload, &payload_identity)?;
    let result = match render(prepared, &payload) {
        Ok(result) => result,
        Err(error) if error.downcast_ref::<UnboundOutputTree>().is_some() => {
            stage.preserve = true;
            return Err(error.context(format!(
                "extension output stage preserved at {}",
                stage.path.display()
            )));
        }
        Err(error) => return Err(error),
    };
    stage.require_payload(&payload, &payload_identity)?;
    crate::cancel::check()?;
    drop(payload_guard);
    validate_unlinked_path(output)?;
    ensure!(
        file_identity(&open_parent_guard(nearest)?)? == nearest_identity,
        "extension export output ancestor identity changed"
    );
    let mut parents =
        ParentChain::create(nearest, &nearest_identity, parent, ParentPolicy::Exclusive)?;
    let parent_guard = open_parent_guard(parent)?;
    let parent_identity = file_identity(&parent_guard)?;
    parents.require_unchanged()?;
    validate_unlinked_path(output)?;
    ensure!(
        &parent_identity == parents.final_identity(&nearest_identity)
            && file_identity(&open_parent_guard(parent)?)? == parent_identity,
        "extension export output parent identity changed"
    );
    if let Err(error) = verify(&result) {
        if error.downcast_ref::<UnboundOutputTree>().is_some() {
            stage.preserve = true;
            return Err(error.context(format!(
                "extension output stage preserved at {}",
                stage.path.display()
            )));
        }
        return Err(error);
    }
    // The verifier may have streamed a large complete source tree. On Unix,
    // a held directory descriptor does not pin the path against rename.
    parents.require_unchanged()?;
    validate_unlinked_path(output)?;
    ensure!(
        directory_identity(nearest)? == nearest_identity
            && directory_identity(parent)? == parent_identity,
        "extension output ancestor changed during final verification"
    );
    publish(&mut stage, &payload, &payload_identity, output, expected)?;
    parents.retain();
    drop(parent_guard);
    drop(stage_guard);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(root: &Path) -> Stage {
        let path = root.join("stage");
        fs::create_dir(&path).unwrap();
        Stage {
            identity: file_identity(&open_parent_guard(&path).unwrap()).unwrap(),
            path,
            payload_identity: None,
            preserve: false,
        }
    }

    #[test]
    fn shared_report_parents_preserve_ownership_and_detect_replacement() {
        let scratch = crate::test_scratch::TestScratch::new("extension-report-parents");
        let root = scratch.as_ref();
        let identity = directory_identity(root).unwrap();
        let shared = root.join("reports");
        let child = shared.join("new");
        fs::create_dir(&shared).unwrap();
        assert!(ParentChain::create(root, &identity, &child, ParentPolicy::Exclusive).is_err());

        // Roll back an unpublished report, leaving the empty shared parent.
        drop(ParentChain::create(root, &identity, &child, ParentPolicy::SharedReport).unwrap());
        assert!(!child.exists());
        assert!(shared.is_dir());

        let parents =
            ParentChain::create(root, &identity, &shared, ParentPolicy::SharedReport).unwrap();
        fs::rename(&shared, root.join("detached")).unwrap();
        fs::create_dir(&shared).unwrap();
        assert!(parents.require_unchanged().is_err());
        drop(parents);
        assert!(shared.is_dir());
    }

    #[test]
    fn shared_report_parents_reject_files_and_links() {
        let scratch = crate::test_scratch::TestScratch::new("extension-report-parent-conflict");
        let root = scratch.as_ref();
        let identity = directory_identity(root).unwrap();
        let check = |path: &Path| {
            assert!(
                ParentChain::create(root, &identity, path, ParentPolicy::SharedReport).is_err()
            );
        };
        let file = root.join("file");
        fs::write(&file, b"foreign").unwrap();
        check(&file);
        assert_eq!(fs::read(file).unwrap(), b"foreign");

        #[cfg(unix)]
        {
            let link = root.join("link");
            std::os::unix::fs::symlink(root, &link).unwrap();
            check(&link);
            assert!(link.is_symlink());
        }
    }

    #[test]
    fn postgres_named_extension_publishes_complete_tree_and_preserves_destination_conflicts() {
        for existing in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-publish");
            let output = scratch.join("out");
            if existing {
                fs::create_dir(&output).unwrap();
            }
            let expected = destination(&output).unwrap();
            let mut stage = stage(scratch.as_ref());
            let (payload, payload_identity) = stage.create_payload().unwrap();
            fs::write(payload.join("complete"), b"tree").unwrap();
            publish(&mut stage, &payload, &payload_identity, &output, expected).unwrap();
            assert_eq!(fs::read(output.join("complete")).unwrap(), b"tree");
        }
        for existing in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-collision");
            let output = scratch.join("out");
            if existing {
                fs::create_dir(&output).unwrap();
            }
            let expected = destination(&output).unwrap();
            if !existing {
                fs::create_dir(&output).unwrap();
            }
            fs::write(output.join("sentinel"), b"untouched").unwrap();
            let mut stage = stage(scratch.as_ref());
            let (payload, payload_identity) = stage.create_payload().unwrap();
            fs::write(payload.join("complete"), b"tree").unwrap();
            assert!(publish(&mut stage, &payload, &payload_identity, &output, expected).is_err());
            assert_eq!(fs::read(output.join("sentinel")).unwrap(), b"untouched");
            assert!(!output.join("complete").exists());
        }
    }

    #[test]
    fn postgres_named_extension_refuses_replaced_stage_and_payload_without_cleaning_foreign_tree() {
        for replace_stage in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-drifted-stage");
            let output = scratch.join("out");
            fs::create_dir(&output).unwrap();
            let expected = destination(&output).unwrap();
            let mut stage = stage(scratch.as_ref());
            let (payload, payload_identity) = stage.create_payload().unwrap();
            fs::write(payload.join("own"), b"owned").unwrap();
            let original = if replace_stage {
                stage.path.clone()
            } else {
                payload.clone()
            };
            fs::rename(&original, scratch.join("detached")).unwrap();
            fs::create_dir(&original).unwrap();
            if replace_stage {
                fs::create_dir(&payload).unwrap();
            }
            let sentinel = payload.join("foreign");
            fs::write(&sentinel, b"do not delete").unwrap();
            assert!(
                publish(
                    &mut stage,
                    &payload,
                    &payload_identity,
                    &output,
                    expected.clone()
                )
                .is_err()
            );
            assert_eq!(destination(&output).unwrap(), expected);
            drop(stage);
            assert_eq!(fs::read(sentinel).unwrap(), b"do not delete");
        }
    }

    #[test]
    fn postgres_named_extension_restores_only_exact_saved_backup_identity() {
        for replace in [false, true] {
            let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-backup");
            let output = scratch.join("out");
            fs::create_dir(&output).unwrap();
            let saved = destination(&output).unwrap().unwrap();
            let mut stage = stage(scratch.as_ref());
            let backup = stage.path.join("previous-empty-output");
            rename_directory_new(&output, &backup).unwrap();
            stage.preserve = true;
            let captured = bind_saved_backup(&stage, &backup, &saved).unwrap();
            if replace {
                fs::rename(&backup, scratch.join("detached")).unwrap();
                fs::create_dir(&backup).unwrap();
                assert!(bind_saved_backup(&stage, &backup, &saved).is_err());
            }
            // A newly added file must not be discarded, even if the saved
            // directory is no longer empty when publication is abandoned.
            fs::write(backup.join("sentinel"), b"preserve").unwrap();
            let restored = restore_saved_backup(&mut stage, &backup, &output, &captured);
            if replace {
                assert!(
                    restored
                        .unwrap_err()
                        .to_string()
                        .contains(&backup.display().to_string())
                );
                assert!(!output.exists());
                assert!(stage.preserve);
                drop(stage);
                assert_eq!(fs::read(backup.join("sentinel")).unwrap(), b"preserve");
            } else {
                restored.unwrap();
                assert!(!stage.preserve);
                assert!(!backup.exists());
                assert_eq!(directory_identity(&output).unwrap(), saved);
                assert_eq!(fs::read(output.join("sentinel")).unwrap(), b"preserve");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn postgres_named_extension_does_not_restore_a_linked_backup() {
        let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-linked-backup");
        let output = scratch.join("out");
        fs::create_dir(&output).unwrap();
        let saved = destination(&output).unwrap().unwrap();
        let foreign = scratch.join("foreign");
        fs::create_dir(&foreign).unwrap();
        fs::write(foreign.join("sentinel"), b"untouched").unwrap();
        let mut stage = stage(scratch.as_ref());
        let backup = stage.path.join("previous-empty-output");
        rename_directory_new(&output, &backup).unwrap();
        stage.preserve = true;
        let captured = bind_saved_backup(&stage, &backup, &saved).unwrap();
        fs::rename(&backup, scratch.join("detached")).unwrap();
        std::os::unix::fs::symlink(&foreign, &backup).unwrap();
        assert!(bind_saved_backup(&stage, &backup, &saved).is_err());
        assert!(restore_saved_backup(&mut stage, &backup, &output, &captured).is_err());
        assert!(!output.exists());
        assert!(stage.preserve);
        drop(stage);
        assert!(
            fs::symlink_metadata(&backup)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(foreign.join("sentinel")).unwrap(), b"untouched");
    }

    #[cfg(unix)]
    #[test]
    fn postgres_named_extension_refuses_linked_stage_payload_and_destination() {
        let scratch = crate::test_scratch::TestScratch::new("pg-named-extension-linked-stage");
        let output = scratch.join("out");
        let foreign = scratch.join("foreign");
        fs::create_dir(&foreign).unwrap();
        fs::write(foreign.join("sentinel"), b"untouched").unwrap();
        std::os::unix::fs::symlink(&foreign, &output).unwrap();
        assert!(destination(&output).is_err());
        fs::remove_file(&output).unwrap();
        let mut stage = stage(scratch.as_ref());
        let (payload, payload_identity) = stage.create_payload().unwrap();
        fs::remove_dir(&payload).unwrap();
        std::os::unix::fs::symlink(&foreign, &payload).unwrap();
        assert!(publish(&mut stage, &payload, &payload_identity, &output, None).is_err());
        assert!(!output.exists());
        drop(stage);
        assert_eq!(fs::read(foreign.join("sentinel")).unwrap(), b"untouched");
        assert!(
            fs::symlink_metadata(&payload)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }
}
