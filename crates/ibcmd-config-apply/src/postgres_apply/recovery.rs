//! Immutable exact preimages. Payloads stay binary in one pack; row names
//! never become filenames and database connection credentials are not stored.
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::physical::TableState;
use crate::{
    portable::PublicationPlan,
    snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp},
};

#[derive(Clone, Debug, Serialize)]
#[serde(deny_unknown_fields)]
struct Blob {
    offset: u64,
    length: u64,
    sha256: [u8; 32],
}

struct Pack {
    file: File,
    offset: u64,
}
impl Pack {
    fn add(&mut self, bytes: &[u8]) -> Result<Blob> {
        let length = u64::try_from(bytes.len())?;
        let reference = Blob {
            offset: self.offset,
            length,
            sha256: Sha256::digest(bytes).into(),
        };
        self.offset = self
            .offset
            .checked_add(length)
            .context("recovery pack offset overflow")?;
        self.file.write_all(bytes)?;
        Ok(reference)
    }
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    name: String,
    part: u32,
    creation: String,
    modified: String,
    attributes: u32,
    data_size: u64,
    payload: Blob,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct Schema {
    id: i64,
    status: i64,
    current: Blob,
    created: Blob,
    dropped: Blob,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest<'a> {
    format: String,
    source_fingerprint: [u8; 32],
    output_fingerprint: [u8; 32],
    active: Vec<Row>,
    staged: Vec<Row>,
    params: Vec<Row>,
    files: Vec<Row>,
    inserted: std::collections::BTreeMap<&'static str, Vec<(String, u32)>>,
    published_schema: Blob,
    output_schema: Blob,
    schema_storage: Vec<Schema>,
    created: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    initial_rows: Option<&'a [ibcmd_restructure::initial::InitialTableRows]>,
    preserved: Vec<TableState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    physical_binding: Option<String>,
}

fn timestamp(value: &StoredTimestamp) -> Result<String> {
    let StoredTimestamp::PostgreSql(text) = value else {
        anyhow::bail!("PostgreSQL recovery needs PostgreSQL timestamp representations")
    };
    Ok(text.clone())
}

fn rows(pack: &mut Pack, source: &[&StoredRow]) -> Result<Vec<Row>> {
    source
        .iter()
        .map(|row| {
            Ok(Row {
                name: row.name.clone(),
                part: row.part,
                creation: timestamp(&row.creation)?,
                modified: timestamp(&row.modified)?,
                attributes: row.attributes,
                data_size: row.data_size,
                payload: pack.add(&row.bytes)?,
            })
        })
        .collect()
}

/// Owned exact preimages of modified rows, not a restorable database backup.
/// Its directory is kept only when commit may have been attempted.
pub(super) struct Artifact {
    dir: PathBuf,
    retained: bool,
}

impl Artifact {
    pub fn path(&self) -> &Path {
        &self.dir
    }

    pub fn retain(&mut self) {
        self.retained = true;
    }

    pub fn seal(&self, created: &[TableState]) -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.dir.join("postimage.json"))?;
        serde_json::to_writer(&mut file, created)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    }
}
impl Drop for Artifact {
    fn drop(&mut self) {
        if !self.retained {
            for name in ["rows.pack", "manifest.json", "postimage.json"] {
                if let Err(error) = fs::remove_file(self.dir.join(name))
                    && error.kind() != std::io::ErrorKind::NotFound
                {
                    eprintln!("Cannot remove PostgreSQL temporary preimage {name}: {error}");
                }
            }
            if let Err(error) = fs::remove_dir(&self.dir) {
                eprintln!(
                    "Cannot remove PostgreSQL temporary preimage directory {}: {error}",
                    self.dir.display()
                );
            }
        }
    }
}

pub(super) fn save(
    root: &Path,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    preserved: &[TableState],
) -> Result<Artifact> {
    fs::create_dir_all(root).context("create PostgreSQL recovery parent")?;
    let existing = plan.context_binding().is_some();
    let prefix = if existing {
        "postgres-module"
    } else {
        "postgres-first"
    };
    let dir = root.join(format!("{prefix}-{}", Uuid::new_v4().simple()));
    fs::create_dir(&dir)?;
    let artifact = Artifact {
        dir,
        retained: false,
    };
    let mut pack = Pack {
        file: OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(artifact.path().join("rows.pack"))?,
        offset: 0,
    };
    let output = plan.output();
    let mut inserted = std::collections::BTreeMap::new();
    let mut changed = |table, before: &[StoredRow], after: &[StoredRow]| {
        let delta = super::physical::delta(before, after);
        inserted.insert(
            table,
            delta
                .inserted
                .iter()
                .map(|row| (row.name.clone(), row.part))
                .collect(),
        );
        rows(&mut pack, &delta.removed)
    };
    let active = changed("config", &source.active, &output.active)?;
    let staged = changed("configsave", &source.staged, &output.staged)?;
    let params = changed("params", &source.params, &output.params)?;
    let files = changed("files", &source.files, &output.files)?;
    let published_schema = pack.add(&source.published_schema)?;
    let output_schema = pack.add(&plan.output().published_schema)?;
    let schema_storage = source
        .schema_storage
        .iter()
        .map(|row| {
            Ok(Schema {
                id: row.id,
                status: row.status,
                current: pack.add(&row.current_schema)?,
                created: pack.add(&row.new_generation_created)?,
                dropped: pack.add(&row.new_generation_dropped)?,
            })
        })
        .collect::<Result<_>>()?;
    pack.file.sync_all()?;
    let manifest = Manifest {
        format: if existing {
            "ibcmd-postgres-existing-module-preimages-v1"
        } else if !plan.initial_rows().is_empty() {
            "ibcmd-postgres-seeded-first-preimages-v1"
        } else {
            "ibcmd-postgres-first-preimages-v1"
        }
        .into(),
        source_fingerprint: source.fingerprint()?,
        output_fingerprint: plan.output().fingerprint()?,
        active,
        staged,
        params,
        files,
        inserted,
        published_schema,
        output_schema,
        schema_storage,
        created: plan
            .created_tables()
            .iter()
            .map(|t| t.name.to_ascii_lowercase())
            .collect(),
        initial_rows: (!plan.initial_rows().is_empty()).then_some(plan.initial_rows()),
        preserved: preserved.to_vec(),
        physical_binding: plan.context_binding().map(str::to_owned),
    };
    // A recovery directory is complete only when this file exists and all
    // referenced binary ranges validate. No existing artifact is overwritten.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(artifact.path().join("manifest.json"))?;
    serde_json::to_writer(&mut file, &manifest)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(artifact)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scratch::TestScratch;

    #[test]
    fn unused_preimage_artifacts_are_removed_and_commit_attempts_are_retained() {
        let root = TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-pg-preimage-{}", Uuid::new_v4().simple())),
        );
        fs::create_dir(&*root).unwrap();
        for retained in [false, true] {
            let dir = root.join(Uuid::new_v4().simple().to_string());
            fs::create_dir(&dir).unwrap();
            let mut artifact = Artifact {
                dir: dir.clone(),
                retained: false,
            };
            let mut pack = Pack {
                file: OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(dir.join("rows.pack"))
                    .unwrap(),
                offset: 0,
            };
            let first = pack.add(&[1, 2, 3]).unwrap();
            let second = pack.add(&[4]).unwrap();
            assert_eq!(
                (first.offset, first.length, second.offset, second.length),
                (0, 3, 3, 1)
            );
            assert_eq!(first.sha256, <[u8; 32]>::from(Sha256::digest([1, 2, 3])));
            pack.file.sync_all().unwrap();
            drop(pack);
            fs::File::create(dir.join("manifest.json")).unwrap();
            artifact.seal(&[]).unwrap();
            if retained {
                artifact.retain();
            }
            drop(artifact);
            assert_eq!(dir.exists(), retained);
            if retained {
                assert_eq!(fs::read(dir.join("rows.pack")).unwrap(), [1, 2, 3, 4]);
            }
        }
        let path = root.to_path_buf();
        drop(root);
        assert!(!path.exists());
    }
}
