//! Inverse of a sealed ordinary first publication without application DDL.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::Path,
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Artifact, Blob, Reader, Row, Schema, require_roster, require_unlinked_root};
use crate::{
    postgres_apply::{context, physical},
    snapshot::{
        ConfigurationSnapshot, StoredRow,
        postgres::{LockedSnapshot, ordinary_public_relation_ids, read},
    },
    sql::postgres::{PgClient, PgConnection, TransactionStatus},
};

pub(in crate::postgres_apply) const POSTIMAGE: &str = "first-metadata-postimage.json";
const FORMAT: &str = "ibcmd-postgres-first-metadata-recovery-v1";
const PREIMAGES: &str = "ibcmd-postgres-first-preimages-v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seal {
    format: String,
    database: context::Database,
    relations: BTreeMap<String, u32>,
    core: Vec<physical::Definition>,
    manifest: [u8; 32],
    pack: [u8; 32],
}

fn digest(path: &Path) -> Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hash.finalize().into());
        }
        hash.update(&buffer[..read]);
    }
}

pub(in crate::postgres_apply) fn seal(
    connection: &mut PgConnection,
    artifact: &Artifact,
    relations: &BTreeMap<String, u32>,
    core: &[physical::Definition],
) -> Result<()> {
    ensure!(
        ordinary_public_relation_ids(connection, TransactionStatus::InTransaction)? == *relations,
        "first metadata publication changed relation identities"
    );
    let path = artifact.path();
    let seal = Seal {
        format: FORMAT.to_owned(),
        database: context::database(connection)?,
        relations: relations.clone(),
        core: core.to_vec(),
        manifest: digest(&path.join("manifest.json"))?,
        pack: digest(&path.join("rows.pack"))?,
    };
    artifact.seal(&[])?;
    artifact.write_json(POSTIMAGE, &seal)?;
    artifact.sync_resident_directories()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preimages {
    format: String,
    source_fingerprint: [u8; 32],
    output_fingerprint: [u8; 32],
    active: Vec<Row>,
    staged: Vec<Row>,
    params: Vec<Row>,
    files: Vec<Row>,
    inserted: BTreeMap<String, Vec<(String, u32)>>,
    published_schema: Blob,
    output_schema: Blob,
    schema_storage: Vec<Schema>,
    created: Vec<String>,
    preserved: Vec<physical::TableState>,
}

fn restore_rows(
    current: &[StoredRow],
    replaced: Vec<StoredRow>,
    inserted: Vec<(String, u32)>,
) -> Result<Vec<StoredRow>> {
    let mut rows = BTreeMap::new();
    for row in current {
        ensure!(
            rows.insert((row.name.clone(), row.part), row.clone())
                .is_none(),
            "duplicate PostgreSQL postimage row"
        );
    }
    for key in inserted {
        ensure!(
            rows.remove(&key).is_some(),
            "recovery row is absent from the postimage"
        );
    }
    for row in replaced {
        ensure!(
            rows.insert((row.name.clone(), row.part), row).is_none(),
            "PostgreSQL preimage would replace an unrelated row"
        );
    }
    Ok(rows.into_values().collect())
}

impl Preimages {
    fn require_target(&self, current: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            self.format == PREIMAGES && self.created.is_empty(),
            "unsupported PostgreSQL first metadata artifact"
        );
        let state = current.validate_for_portable_apply()?;
        ensure!(
            current.fingerprint()? == self.output_fingerprint
                && state.active.is_some()
                && state.staged.is_none(),
            "first metadata postimage changed since apply"
        );
        Ok(())
    }

    fn restore(
        mut self,
        directory: &Path,
        current: &ConfigurationSnapshot,
    ) -> Result<ConfigurationSnapshot> {
        self.require_target(current)?;
        let mut reader = Reader::open(directory)?;
        let mut restore = |name, current: &[StoredRow], replaced| {
            let keys = self
                .inserted
                .remove(name)
                .context("missing PostgreSQL delta table")?;
            restore_rows(current, reader.rows(replaced)?, keys)
        };
        let active = restore("config", &current.active, self.active)?;
        let staged = restore("configsave", &current.staged, self.staged)?;
        let params = restore("params", &current.params, self.params)?;
        let files = restore("files", &current.files, self.files)?;
        ensure!(
            self.inserted.is_empty(),
            "unclassified PostgreSQL delta table"
        );
        let published_schema = reader.blob(&self.published_schema)?;
        let output_schema = reader.blob(&self.output_schema)?;
        let schema_storage = self
            .schema_storage
            .into_iter()
            .map(|state| state.unpack(&mut reader))
            .collect::<Result<_>>()?;
        ensure!(
            reader.offset == reader.length && output_schema == current.published_schema,
            "first metadata recovery pack extent or output schema differs"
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
            source.fingerprint()? == self.source_fingerprint
                && state.is_first_application()
                && state.staged.is_some(),
            "first metadata recovery source fingerprint or stage differs"
        );
        Ok(source)
    }
}

pub(in crate::postgres_apply) fn recover(client: &PgClient, directory: &Path) -> Result<()> {
    require_unlinked_root(directory)?;
    require_roster(directory, &["postimage.json", POSTIMAGE])?;
    let seal: Seal = serde_json::from_reader(File::open(directory.join(POSTIMAGE))?)?;
    let manifest = fs::read(directory.join("manifest.json"))?;
    let tables: Vec<physical::TableState> =
        serde_json::from_reader(File::open(directory.join("postimage.json"))?)?;
    ensure!(
        seal.format == FORMAT
            && <[u8; 32]>::from(Sha256::digest(&manifest)) == seal.manifest
            && digest(&directory.join("rows.pack"))? == seal.pack
            && tables.is_empty(),
        "first metadata recovery artifact changed"
    );
    let preimages: Preimages = serde_json::from_slice(&manifest)?;
    let preserved = preimages.preserved.clone();
    client.with_session(|connection| {
        ensure!(
            context::database(connection)? == seal.database,
            "first metadata recovery belongs to a different PostgreSQL database"
        );
        let mut transaction =
            LockedSnapshot::begin_with_bound_inventory(connection, &seal.relations)?;
        physical::canonical_output(transaction.connection())?;
        physical::require_initial_extensions(transaction.connection())?;
        seal.require_physical(transaction.connection(), &preserved)?;
        let source = preimages.restore(directory, transaction.snapshot())?;
        physical::validate_write(transaction.snapshot(), &source)?;
        let (current, connection) = transaction.source_and_connection()?;
        physical::write(connection, current, &source)?;
        transaction.commit(|connection, _| {
            ensure!(
                read(connection)?.fingerprint()? == source.fingerprint()?,
                "PostgreSQL metadata recovery did not restore the exact stage"
            );
            seal.require_physical(connection, &preserved)
        })
    })
}

impl Seal {
    fn require_physical(
        &self,
        connection: &mut PgConnection,
        preserved: &[physical::TableState],
    ) -> Result<()> {
        ensure!(
            context::database(connection)? == self.database
                && ordinary_public_relation_ids(connection, TransactionStatus::InTransaction)?
                    == self.relations
                && physical::require_core_layout(connection)? == self.core,
            "first metadata recovery physical state changed"
        );
        physical::verify_preserved(connection, preserved)
    }
}
