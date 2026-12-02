//! Immutable exact preimages. Payloads stay binary in one pack; row names
//! never become filenames and database connection credentials are not stored.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::initial::{InitialTableRows, validate_initial_tables};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapOptions;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::context::PhysicalContext;
use super::empty;
use super::physical::TableState;
use crate::{
    portable::PublicationPlan,
    snapshot::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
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

#[derive(Deserialize, Serialize)]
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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Schema {
    id: i64,
    status: i64,
    current: Blob,
    created: Blob,
    dropped: Blob,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    source_fingerprint: [u8; 32],
    output_fingerprint: [u8; 32],
    active: Vec<Row>,
    staged: Vec<Row>,
    params: Vec<Row>,
    files: Vec<Row>,
    published_schema: Blob,
    output_schema: Blob,
    schema_storage: Vec<Schema>,
    created: Vec<String>,
    preserved: Vec<TableState>,
    #[serde(default)]
    physical_context: Option<PhysicalContext>,
    #[serde(default)]
    physical_binding: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    structural: Option<empty::Recovery>,
    /// Present only in the new first-only seeded format. The descriptor
    /// stage and typed schema must reproduce this complete vector on load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initial_rows: Option<Vec<InitialTableRows>>,
}

const LEGACY_FIRST_FORMAT: &str = "ibcmd-postgres-first-recovery-v1";
const PUBLICATION_FORMAT: &str = "ibcmd-postgres-publication-recovery-v2";
const SEEDED_FIRST_FORMAT: &str = "ibcmd-postgres-seeded-first-recovery-v1";

fn timestamp(value: &StoredTimestamp) -> Result<String> {
    let StoredTimestamp::PostgreSql(text) = value else {
        anyhow::bail!("PostgreSQL recovery needs PostgreSQL timestamp representations")
    };
    Ok(text.clone())
}

fn rows(pack: &mut Pack, source: &[StoredRow]) -> Result<Vec<Row>> {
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

pub(super) fn save(
    root: &Path,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
    preserved: &[TableState],
    context: &PhysicalContext,
    structural: Option<&empty::Prepared>,
) -> Result<PathBuf> {
    fs::create_dir_all(root).context("create PostgreSQL recovery parent")?;
    let dir = root.join(format!("postgres-publication-{}", Uuid::new_v4().simple()));
    fs::create_dir(&dir)?;
    let mut pack = Pack {
        file: OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("rows.pack"))?,
        offset: 0,
    };
    let active = rows(&mut pack, &source.active)?;
    let staged = rows(&mut pack, &source.staged)?;
    let params = rows(&mut pack, &source.params)?;
    let files = rows(&mut pack, &source.files)?;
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
    let seeded = !plan.initial_rows().is_empty();
    ensure!(
        !seeded || (source.validate()?.is_first_application() && structural.is_none()),
        "initial records require a first-only recovery plan"
    );
    let manifest = Manifest {
        format: if seeded {
            SEEDED_FIRST_FORMAT
        } else {
            PUBLICATION_FORMAT
        }
        .into(),
        source_fingerprint: source.fingerprint()?,
        output_fingerprint: plan.output().fingerprint()?,
        active,
        staged,
        params,
        files,
        published_schema,
        output_schema,
        schema_storage,
        created: structural
            .map(|plan| plan.created.clone())
            .unwrap_or_else(|| {
                plan.created_tables()
                    .iter()
                    .map(|t| t.name.to_ascii_lowercase())
                    .collect()
            }),
        preserved: preserved.to_vec(),
        physical_context: Some(context.clone()),
        physical_binding: Some(context.binding(source)?),
        structural: structural.map(|plan| plan.recovery.clone()),
        initial_rows: seeded.then(|| plan.initial_rows().to_vec()),
    };
    // A recovery directory is complete only when this file exists and all
    // referenced binary ranges validate. No existing artifact is overwritten.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("manifest.json"))?;
    serde_json::to_writer(&mut file, &manifest)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(dir)
}

pub(super) struct Recovery {
    pub source: ConfigurationSnapshot,
    output_fingerprint: [u8; 32],
    pub created: Vec<String>,
    pub preserved: Vec<TableState>,
    pub created_states: Vec<TableState>,
    pub physical_context: Option<PhysicalContext>,
    pub output_schema: Vec<u8>,
    pub structural: Option<empty::Recovery>,
    pub initial_rows: Vec<InitialTableRows>,
}

pub(super) fn seal(dir: &Path, created: &[TableState]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("postimage.json"))?;
    serde_json::to_writer(&mut file, created)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}

impl Recovery {
    pub fn require_postimage(&self, current: &ConfigurationSnapshot) -> Result<()> {
        current.validate()?;
        ensure!(
            current.fingerprint()? == self.output_fingerprint,
            "PostgreSQL postimage changed since first apply; recovery would overwrite later work"
        );
        Ok(())
    }
}

fn blob(file: &mut File, reference: &Blob) -> Result<Vec<u8>> {
    ensure!(
        reference
            .offset
            .checked_add(reference.length)
            .is_some_and(|end| end <= file.metadata().map(|m| m.len()).unwrap_or(0)),
        "recovery payload range exceeds its pack"
    );
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(usize::try_from(reference.length)?)?;
    bytes.resize(usize::try_from(reference.length)?, 0);
    file.seek(SeekFrom::Start(reference.offset))?;
    file.read_exact(&mut bytes)?;
    ensure!(
        <[u8; 32]>::from(Sha256::digest(&bytes)) == reference.sha256,
        "recovery payload digest differs"
    );
    Ok(bytes)
}

fn unpack_rows(file: &mut File, source: Vec<Row>) -> Result<Vec<StoredRow>> {
    source
        .into_iter()
        .map(|row| {
            Ok(StoredRow {
                name: row.name,
                part: row.part,
                creation: StoredTimestamp::PostgreSql(row.creation),
                modified: StoredTimestamp::PostgreSql(row.modified),
                attributes: row.attributes,
                data_size: row.data_size,
                bytes: blob(file, &row.payload)?,
            })
        })
        .collect()
}

pub(super) fn load(dir: &Path) -> Result<Recovery> {
    let manifest: Manifest = serde_json::from_reader(File::open(dir.join("manifest.json"))?)?;
    let legacy = manifest.format == LEGACY_FIRST_FORMAT;
    let seeded = manifest.format == SEEDED_FIRST_FORMAT;
    ensure!(
        legacy || seeded || manifest.format == PUBLICATION_FORMAT,
        "unsupported PostgreSQL recovery format"
    );
    ensure!(
        manifest.initial_rows.is_some() == seeded,
        "initial record proof does not match PostgreSQL recovery format"
    );
    let mut file = File::open(dir.join("rows.pack"))?;
    let schema_storage = manifest
        .schema_storage
        .into_iter()
        .map(|state| {
            Ok(SchemaState {
                id: state.id,
                status: state.status,
                current_schema: blob(&mut file, &state.current)?,
                new_generation_created: blob(&mut file, &state.created)?,
                new_generation_dropped: blob(&mut file, &state.dropped)?,
            })
        })
        .collect::<Result<_>>()?;
    let source = ConfigurationSnapshot {
        active: unpack_rows(&mut file, manifest.active)?,
        staged: unpack_rows(&mut file, manifest.staged)?,
        params: unpack_rows(&mut file, manifest.params)?,
        files: unpack_rows(&mut file, manifest.files)?,
        published_schema: blob(&mut file, &manifest.published_schema)?,
        schema_storage,
    };
    ensure!(
        source.fingerprint()? == manifest.source_fingerprint,
        "recovery source fingerprint differs"
    );
    source.validate()?;
    if legacy {
        ensure!(
            source.validate()?.is_first_application(),
            "legacy recovery artifact cannot describe an existing publication"
        );
    } else {
        let context = manifest
            .physical_context
            .as_ref()
            .context("recovery artifact has no physical context")?;
        ensure!(
            manifest.physical_binding.as_deref() == Some(context.binding(&source)?.as_str()),
            "recovery physical source binding differs"
        );
    }
    let output_schema = blob(&mut file, &manifest.output_schema)?;
    let initial_rows = if let Some(rows) = manifest.initial_rows {
        ensure!(
            manifest.structural.is_none(),
            "seeded first recovery cannot contain structural operations"
        );
        let context = manifest
            .physical_context
            .as_ref()
            .context("seeded first recovery lacks physical context")?;
        validate_seeded_first(&source, &output_schema, context, &rows)?;
        rows
    } else {
        Vec::new()
    };
    if let Some(structural) = &manifest.structural {
        ensure!(!legacy, "legacy recovery has structural operations");
        structural.require_binding(
            &manifest
                .physical_context
                .as_ref()
                .context("structural recovery lacks physical binding")?
                .binding(&source)?,
        )?;
        structural.validate(&source, &output_schema)?;
    }

    let table_names = |bytes: &[u8]| -> Result<std::collections::BTreeSet<String>> {
        use crate::restructure::schema::{DbSchema, physical_tables};
        let schema = DbSchema::parse(bytes)?;
        let mut names = std::collections::BTreeSet::new();
        for position in 0..schema.len() {
            names.extend(
                physical_tables(&schema.view(position)?)?
                    .into_iter()
                    .map(|t| t.name.to_ascii_lowercase()),
            );
        }
        Ok(names)
    };
    let old = table_names(&source.published_schema)?;
    let new = table_names(&output_schema)?;
    ensure!(
        new.difference(&old)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            == manifest
                .created
                .iter()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>(),
        "recovery new-table inventory differs from schema transition"
    );
    let created_states: Vec<TableState> =
        serde_json::from_reader(File::open(dir.join("postimage.json"))?)?;
    let expected = manifest
        .created
        .iter()
        .cloned()
        .chain(
            manifest
                .structural
                .as_ref()
                .map(|structural| structural.names())
                .unwrap_or_default(),
        )
        .collect::<std::collections::BTreeSet<_>>();
    ensure!(
        created_states.len() == expected.len()
            && created_states
                .iter()
                .map(|state| state.name.clone())
                .collect::<std::collections::BTreeSet<_>>()
                == expected,
        "recovery physical table inventory differs"
    );
    Ok(Recovery {
        source,
        output_fingerprint: manifest.output_fingerprint,
        created: manifest.created,
        preserved: manifest.preserved,
        created_states,
        physical_context: manifest.physical_context,
        output_schema,
        structural: manifest.structural,
        initial_rows,
    })
}

/// The artifact cannot redefine the expected records or remove one group.
/// Replan the immutable original staged descriptors with the bound profile;
/// random cache generation IDs and the chosen clock do not participate in
/// the physical schema or the configuration-generated record values.
fn validate_seeded_first(
    source: &ConfigurationSnapshot,
    output_schema: &[u8],
    context: &PhysicalContext,
    rows: &[InitialTableRows],
) -> Result<()> {
    ensure!(
        source.validate()?.is_first_application() && !rows.is_empty(),
        "seeded PostgreSQL recovery requires generated records from a first stage"
    );
    let now = &source
        .staged
        .first()
        .context("seeded first stage is absent")?
        .creation;
    let plan = crate::portable::plan_first(
        source,
        &BootstrapOptions {
            profile: context.bootstrap_profile(),
            ..Default::default()
        },
        now,
    )?;
    validate_initial_tables(plan.created_tables(), rows)?;
    ensure!(
        plan.output().published_schema == output_schema && plan.initial_rows() == rows,
        "seeded PostgreSQL recovery records or schema differ from original staged descriptors"
    );
    Ok(())
}
