//! Immutable exact preimages. Payloads stay binary in one pack; row names
//! never become filenames and database connection credentials are not stored.
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(super) mod first_metadata;
#[cfg(test)]
mod historical_first;

use super::physical::TableState;
use super::{context, populated};
use crate::{
    portable::PublicationPlan,
    snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    fn create(dir: &Path) -> Result<Self> {
        Ok(Self {
            file: OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join("rows.pack"))?,
            offset: 0,
        })
    }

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

#[derive(Serialize, Deserialize)]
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Schema {
    id: i64,
    status: i64,
    current: Blob,
    created: Blob,
    dropped: Blob,
}

impl Schema {
    fn pack(pack: &mut Pack, state: &crate::snapshot::SchemaState) -> Result<Self> {
        Ok(Self {
            id: state.id,
            status: state.status,
            current: pack.add(&state.current_schema)?,
            created: pack.add(&state.new_generation_created)?,
            dropped: pack.add(&state.new_generation_dropped)?,
        })
    }

    fn unpack(self, reader: &mut Reader) -> Result<crate::snapshot::SchemaState> {
        Ok(crate::snapshot::SchemaState {
            id: self.id,
            status: self.status,
            current_schema: reader.blob(&self.current)?,
            new_generation_created: reader.blob(&self.created)?,
            new_generation_dropped: reader.blob(&self.dropped)?,
        })
    }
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    empty_core_tables: Vec<String>,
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

const RESIDENT_FORMAT: &str = "ibcmd-postgres-existing-catalog-resident-v1";
const ENUM_FORMAT: &str = "ibcmd-postgres-retained-enum-order-v1";
pub(super) const ENUM_POSTIMAGE: &str = "enum-postimage.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EnumAdmission {
    pub relations: BTreeMap<String, u32>,
    pub clock: String,
    pub mobile_generation: [u8; 16],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EnumManifest {
    format: String,
    source_fingerprint: [u8; 32],
    output_fingerprint: [u8; 32],
    context: context::Record,
    admission: EnumAdmission,
    active: Vec<Row>,
    staged: Vec<Row>,
    params: Vec<Row>,
    files: Vec<Row>,
    published_schema: Blob,
    schema_storage: Vec<Schema>,
}

pub(super) struct EnumImage {
    pub source: ConfigurationSnapshot,
    pub output_fingerprint: [u8; 32],
    pub context: context::Record,
    pub admission: EnumAdmission,
    pub postimage: TableState,
}

pub(super) fn save_enum(
    root: &Path,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    context: context::Record,
    relations: &BTreeMap<String, u32>,
    clock: &StoredTimestamp,
    mobile_generation: Uuid,
) -> Result<Artifact> {
    plan.require_context_binding(&context.binding(source)?)?;
    let artifact = Artifact::create(root, "postgres-enum")?;
    let mut pack = Pack::create(artifact.path())?;
    let manifest = EnumManifest {
        format: ENUM_FORMAT.to_owned(),
        source_fingerprint: source.fingerprint()?,
        output_fingerprint: plan.output().fingerprint()?,
        context,
        admission: EnumAdmission {
            relations: relations.clone(),
            clock: timestamp(clock)?,
            mobile_generation: *mobile_generation.as_bytes(),
        },
        active: rows(&mut pack, &source.active.iter().collect::<Vec<_>>())?,
        staged: rows(&mut pack, &source.staged.iter().collect::<Vec<_>>())?,
        params: rows(&mut pack, &source.params.iter().collect::<Vec<_>>())?,
        files: rows(&mut pack, &source.files.iter().collect::<Vec<_>>())?,
        published_schema: pack.add(&source.published_schema)?,
        schema_storage: source
            .schema_storage
            .iter()
            .map(|state| Schema::pack(&mut pack, state))
            .collect::<Result<_>>()?,
    };
    pack.file.sync_all()?;
    artifact.write_json("manifest.json", &manifest)?;
    Ok(artifact)
}

fn require_unlinked_root(dir: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(dir)?;
    ensure!(
        metadata.file_type().is_dir(),
        "linked PostgreSQL recovery artifact"
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            metadata.file_attributes() & 0x400 == 0,
            "linked PostgreSQL recovery artifact"
        );
    }
    Ok(())
}

pub(super) fn load_enum(dir: &Path) -> Result<EnumImage> {
    require_unlinked_root(dir)?;
    require_roster(dir, &[ENUM_POSTIMAGE])?;
    let manifest: EnumManifest = serde_json::from_reader(File::open(dir.join("manifest.json"))?)?;
    ensure!(
        manifest.format == ENUM_FORMAT
            && manifest.admission.mobile_generation != [0; 16]
            && manifest
                .context
                .inventory
                .iter()
                .eq(manifest.admission.relations.keys()),
        "invalid PostgreSQL Enum artifact format or inventory"
    );
    let mut reader = Reader::open(dir)?;
    let source = ConfigurationSnapshot {
        active: reader.rows(manifest.active)?,
        staged: reader.rows(manifest.staged)?,
        params: reader.rows(manifest.params)?,
        files: reader.rows(manifest.files)?,
        published_schema: reader.blob(&manifest.published_schema)?,
        schema_storage: manifest
            .schema_storage
            .into_iter()
            .map(|state| state.unpack(&mut reader))
            .collect::<Result<_>>()?,
    };
    let shape = source.validate_for_portable_apply()?;
    ensure!(
        reader.offset == reader.length
            && shape.staged.is_some()
            && !shape.is_first_application()
            && source.fingerprint()? == manifest.source_fingerprint,
        "PostgreSQL Enum artifact source differs"
    );
    Ok(EnumImage {
        source,
        context: manifest.context,
        output_fingerprint: manifest.output_fingerprint,
        admission: manifest.admission,
        postimage: serde_json::from_reader(File::open(dir.join(ENUM_POSTIMAGE))?)?,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResidentManifest {
    format: String,
    source_fingerprint: [u8; 32],
    output_fingerprint: [u8; 32],
    context: context::Record,
    recovery: populated::Recovery,
    active: Vec<Row>,
    staged: Vec<Row>,
    params: Vec<Row>,
    files: Vec<Row>,
    published_schema: Blob,
    output_schema: Blob,
    schema_storage: Vec<Schema>,
}

pub(super) fn save_resident(
    root: &Path,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    context: context::Record,
    prepared: &populated::Prepared,
) -> Result<Artifact> {
    let artifact = Artifact::create(root, "postgres-catalog")?;
    let mut pack = Pack::create(artifact.path())?;
    let mut all_rows = |rows_: &[StoredRow]| rows(&mut pack, &rows_.iter().collect::<Vec<_>>());
    let active = all_rows(&source.active)?;
    let staged = all_rows(&source.staged)?;
    let params = all_rows(&source.params)?;
    let files = all_rows(&source.files)?;
    let published_schema = pack.add(&source.published_schema)?;
    let output_schema = pack.add(&plan.output().published_schema)?;
    let schema_storage = source
        .schema_storage
        .iter()
        .map(|state| Schema::pack(&mut pack, state))
        .collect::<Result<_>>()?;
    pack.file.sync_all()?;
    ensure!(
        plan.context_binding() == Some(context.binding(source)?.as_str()),
        "resident artifact context differs from held publication"
    );
    prepared.recovery.validate(
        source,
        &plan.output().published_schema,
        plan.output().fingerprint()?,
        &context.binding(source)?,
    )?;
    prepared
        .recovery
        .require_unchanged_inventory(&context.inventory)?;
    let manifest = ResidentManifest {
        format: RESIDENT_FORMAT.into(),
        source_fingerprint: source.fingerprint()?,
        output_fingerprint: plan.output().fingerprint()?,
        context,
        recovery: prepared.recovery.clone(),
        active,
        staged,
        params,
        files,
        published_schema,
        output_schema,
        schema_storage,
    };
    artifact.write_json("manifest.json", &manifest)?;
    Ok(artifact)
}

pub(super) struct Resident {
    pub source: ConfigurationSnapshot,
    pub output_schema: Vec<u8>,
    pub output_fingerprint: [u8; 32],
    pub context: context::Record,
    pub recovery: populated::Recovery,
}

struct Reader {
    file: File,
    offset: u64,
    length: u64,
}
impl Reader {
    fn open(dir: &Path) -> Result<Self> {
        let file = File::open(dir.join("rows.pack"))?;
        let length = file.metadata()?.len();
        Ok(Self {
            file,
            offset: 0,
            length,
        })
    }

    fn blob(&mut self, reference: &Blob) -> Result<Vec<u8>> {
        ensure!(
            reference.offset == self.offset
                && reference
                    .offset
                    .checked_add(reference.length)
                    .is_some_and(|end| end <= self.length),
            "invalid resident recovery pack extent"
        );
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(usize::try_from(reference.length)?)?;
        bytes.resize(usize::try_from(reference.length)?, 0);
        self.file.seek(SeekFrom::Start(reference.offset))?;
        self.file.read_exact(&mut bytes)?;
        ensure!(
            <[u8; 32]>::from(Sha256::digest(&bytes)) == reference.sha256,
            "resident recovery payload digest differs"
        );
        self.offset = reference.offset + reference.length;
        Ok(bytes)
    }
    fn rows(&mut self, rows: Vec<Row>) -> Result<Vec<StoredRow>> {
        rows.into_iter()
            .map(|row| {
                Ok(StoredRow {
                    name: row.name,
                    part: row.part,
                    creation: StoredTimestamp::PostgreSql(row.creation),
                    modified: StoredTimestamp::PostgreSql(row.modified),
                    attributes: row.attributes,
                    data_size: row.data_size,
                    bytes: self.blob(&row.payload)?,
                })
            })
            .collect()
    }
}

fn require_roster(dir: &Path, postimages: &[&str]) -> Result<()> {
    // No arbitrary paths or SQL text come from the manifest.
    let mut names = std::collections::BTreeSet::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        ensure!(
            meta.file_type().is_file(),
            "unclassified resident artifact entry"
        );
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                meta.file_attributes() & 0x400 == 0,
                "linked resident artifact entry"
            );
        }
        names.insert(
            entry
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid artifact file name"))?,
        );
    }
    ensure!(
        names
            == ["manifest.json", "rows.pack"]
                .into_iter()
                .chain(postimages.iter().copied())
                .map(str::to_owned)
                .collect(),
        "unexpected resident artifact roster"
    );
    Ok(())
}

pub(super) fn load_resident(dir: &Path) -> Result<Resident> {
    require_roster(dir, &["populated-postimage.json"])?;
    let manifest: ResidentManifest =
        serde_json::from_reader(File::open(dir.join("manifest.json"))?)?;
    ensure!(
        manifest.format == RESIDENT_FORMAT,
        "unsupported PostgreSQL resident artifact format"
    );
    let mut reader = Reader::open(dir)?;
    let active = reader.rows(manifest.active)?;
    let staged = reader.rows(manifest.staged)?;
    let params = reader.rows(manifest.params)?;
    let files = reader.rows(manifest.files)?;
    let published_schema = reader.blob(&manifest.published_schema)?;
    let output_schema = reader.blob(&manifest.output_schema)?;
    let schema_storage = manifest
        .schema_storage
        .into_iter()
        .map(|state| state.unpack(&mut reader))
        .collect::<Result<_>>()?;
    ensure!(
        reader.offset == reader.length,
        "trailing resident recovery bytes"
    );
    let source = ConfigurationSnapshot {
        active,
        staged,
        params,
        files,
        published_schema,
        schema_storage,
    };
    let state = source.validate_for_portable_apply()?;
    ensure!(
        state.staged.is_some()
            && !state.is_first_application()
            && source.fingerprint()? == manifest.source_fingerprint,
        "resident recovery source differs"
    );
    manifest.recovery.validate(
        &source,
        &output_schema,
        manifest.output_fingerprint,
        &manifest.context.binding(&source)?,
    )?;
    manifest
        .recovery
        .require_unchanged_inventory(&manifest.context.inventory)?;
    Ok(Resident {
        source,
        output_schema,
        output_fingerprint: manifest.output_fingerprint,
        context: manifest.context,
        recovery: manifest.recovery,
    })
}

impl Artifact {
    fn create(root: &Path, family: &str) -> Result<Self> {
        fs::create_dir_all(root).context("create PostgreSQL recovery artifact parent")?;
        let dir = root.join(format!("{family}-{}", Uuid::new_v4().simple()));
        fs::create_dir(&dir)?;
        Ok(Self {
            dir,
            retained: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    pub fn retain(&mut self) {
        self.retained = true;
    }

    /// The resident artifact's files were individually flushed. Unix also
    /// flushes the directory entries before the database commit, including
    /// newly created recovery parents. No checked portable Windows directory
    /// flush is available in the current dependency set; the documented
    /// contract is process/transaction recovery, not host-crash durability.
    pub(super) fn sync_resident_directories(&self) -> Result<()> {
        #[cfg(unix)]
        {
            let absolute = fs::canonicalize(&self.dir)
                .context("resolve resident recovery directory for precommit flush")?;
            for directory in absolute.ancestors() {
                File::open(directory)?.sync_all().with_context(|| {
                    format!("flush resident recovery directory {}", directory.display())
                })?;
            }
        }
        Ok(())
    }

    pub fn seal(&self, created: &[TableState]) -> Result<()> {
        self.write_json("postimage.json", created)
    }

    pub(super) fn seal_enum(&self, table: &TableState) -> Result<()> {
        self.write_json(ENUM_POSTIMAGE, table)?;
        self.sync_resident_directories()
    }

    fn write_json(&self, name: &str, value: &(impl Serialize + ?Sized)) -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.dir.join(name))?;
        serde_json::to_writer(&mut file, value)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    }
}
impl Drop for Artifact {
    fn drop(&mut self) {
        if !self.retained {
            for name in [
                "rows.pack",
                "manifest.json",
                "postimage.json",
                "populated-postimage.json",
                first_metadata::POSTIMAGE,
                ENUM_POSTIMAGE,
            ] {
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
        } else if !plan.existing_initial_rows().is_empty() {
            "ibcmd-postgres-core-seeded-first-preimages-v1"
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
        // Service payloads can contain credentials. The seal fingerprints the
        // entire postimage, so the manifest only needs the empty target names.
        empty_core_tables: plan
            .existing_initial_rows()
            .iter()
            .map(|group| group.table().to_ascii_lowercase())
            .collect(),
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
