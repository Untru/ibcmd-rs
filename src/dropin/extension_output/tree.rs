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
    io::Read,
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

fn report_paths(report: &StorageImageSourceExportReport) -> Result<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::from([PathBuf::from("ConfigDumpInfo.xml")]);
    for output in report
        .storage
        .entries
        .iter()
        .flat_map(|entry| &entry.outputs)
    {
        let path = PathBuf::from(output);
        ensure!(
            !path.as_os_str().is_empty()
                && path
                    .components()
                    .all(|component| matches!(component, std::path::Component::Normal(_))),
            "unclassified extension output path {output:?}"
        );
        files.insert(path);
    }
    ensure!(
        files.contains(Path::new("Configuration.xml")),
        "missing root output report"
    );
    Ok(files)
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
            let kind = entry.file_type()?;
            crate::infobase::export_commands::validate_unlinked_path(&path)?;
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
    ensure!(
        report.storage.failed == 0
            && report.storage.opaque == 0
            && report.storage.supported == report.storage.logical_entries
            && report.storage.entries.len() == report.storage.logical_entries,
        "extension writer is incomplete: {} failed and {} opaque storage rows",
        report.storage.failed,
        report.storage.opaque
    );
    let expected = report_paths(report)?;
    ensure!(
        report.files_written == expected.len(),
        "extension writer omitted or added reported files"
    );
    seal_tree(payload, Some(&expected), true).map_err(|error| error.context(UnboundOutputTree))
}

pub(crate) fn verify_tree(root: &Path, witness: &TreeWitness, cooperative: bool) -> Result<()> {
    let actual =
        seal_tree(root, None, cooperative).map_err(|error| error.context(UnboundOutputTree))?;
    ensure!(&actual == witness, UnboundOutputTree);
    Ok(())
}
