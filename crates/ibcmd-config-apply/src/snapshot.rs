//! Physical configuration inputs shared by apply planners.
//!
//! An empty `Config` has no previous generation. Recognizing it does not
//! supply the schema/service bootstrap that an executor must publish with
//! the first configuration. A nonempty damaged `Config` is never initial.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use ibcmd_restructure_engine::restructure::{plan::configuration_uuid, storage};
use sha2::{Digest, Sha256};

use crate::mssql_config_apply::versions::{
    VersionsRow, parse_dynamic_history, parse_versions_plain,
};

pub mod file;
pub mod mssql;
pub mod postgres;
pub(crate) mod repair;

/// Preserve the physical representation, including the backend that owns it.
/// Converting a File BCD value into SQL text is an executor decision, not a
/// valid way of comparing two physical preimages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredTimestamp {
    File([u8; 7]),
    SqlServer(String),
    PostgreSql(String),
}

/// A complete physical part; timestamps and attributes are preconditions too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredRow {
    pub name: String,
    pub part: u32,
    pub creation: StoredTimestamp,
    pub modified: StoredTimestamp,
    pub attributes: u32,
    /// The stored length of the entire logical row, shared by its parts.
    pub data_size: u64,
    pub bytes: Vec<u8>,
}

/// A schema generation in physical storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaState {
    pub id: i64,
    pub status: i64,
    pub current_schema: Vec<u8>,
    pub new_generation_created: Vec<u8>,
    pub new_generation_dropped: Vec<u8>,
}

/// The main configuration and service preimages. Executors bind additional
/// application tables and extension/CAS state when their plan reads them;
/// this identity must not be used as evidence for inputs absent from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationSnapshot {
    pub active: Vec<StoredRow>,
    pub staged: Vec<StoredRow>,
    pub params: Vec<StoredRow>,
    pub files: Vec<StoredRow>,
    pub published_schema: Vec<u8>,
    pub schema_storage: Vec<SchemaState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActiveConfiguration {
    Uninitialized,
    Applied(VersionsRow),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationState {
    pub active: ActiveConfiguration,
    pub staged: Option<VersionsRow>,
}

impl ConfigurationState {
    pub fn is_first_application(&self) -> bool {
        matches!(self.active, ActiveConfiguration::Uninitialized) && self.staged.is_some()
    }
}

type RowGroups<'a> = BTreeMap<String, BTreeMap<u32, &'a StoredRow>>;

fn group_rows<'a>(table: &str, rows: &'a [StoredRow]) -> Result<RowGroups<'a>> {
    let mut groups: RowGroups<'_> = BTreeMap::new();
    for row in rows {
        ensure!(
            !row.name.is_empty() && !row.name.contains('\0'),
            "{table}: invalid row name"
        );
        let name = row.name.to_lowercase();
        ensure!(
            groups
                .entry(name)
                .or_default()
                .insert(row.part, row)
                .is_none(),
            "{table}: duplicate row key {} part {}",
            row.name,
            row.part
        );
    }
    for (name, parts) in &groups {
        let first = parts
            .get(&0)
            .with_context(|| format!("{table}.{name}: no first part"))?;
        let mut size = 0u64;
        for (expected, (&number, row)) in parts.iter().enumerate() {
            ensure!(
                u32::try_from(expected)? == number,
                "{table}.{name}: missing part {expected}"
            );
            ensure!(
                row.data_size == first.data_size,
                "{table}.{name}: inconsistent part sizes"
            );
            size = size
                .checked_add(u64::try_from(row.bytes.len())?)
                .context("row size overflow")?;
        }
        ensure!(
            size == first.data_size,
            "{table}.{name}: incomplete data ({size} / {})",
            first.data_size
        );
    }
    Ok(groups)
}

fn logical_row(groups: &RowGroups<'_>, name: &str) -> Option<Vec<u8>> {
    groups.get(name).map(|parts| {
        parts
            .values()
            .flat_map(|row| row.bytes.iter().copied())
            .collect()
    })
}

/// Assemble one stored logical row through the same complete-part checks as
/// configuration validation. Backend fact readers retain its packed bytes.
pub(crate) fn logical_stored_row(
    table: &str,
    rows: &[StoredRow],
    name: &str,
) -> Result<Option<Vec<u8>>> {
    Ok(logical_row(&group_rows(table, rows)?, &name.to_lowercase()))
}

/// Selected backend fact readers must still prove every physical group
/// before interpreting its logical payload, even outside a full snapshot.
pub(crate) fn require_complete_rows(table: &str, rows: &[StoredRow]) -> Result<()> {
    group_rows(table, rows).map(|_| ())
}

fn read_versions(groups: &RowGroups<'_>, table: &str) -> Result<VersionsRow> {
    let bytes = logical_row(groups, "versions")
        .with_context(|| format!("{table} holds no versions row"))?;
    let plain = inflate_complete_row(&bytes).with_context(|| format!("{table}.versions stream"))?;
    let versions = parse_versions_plain(&plain).with_context(|| format!("{table}.versions"))?;
    let mut names = BTreeSet::new();
    for (name, _) in &versions.entries {
        ensure!(
            !name.is_empty() && names.insert(name.to_lowercase()),
            "{table}.versions: duplicate or empty entry {name}"
        );
    }
    Ok(versions)
}

/// A full import of precisely the active configuration may carry the same
/// versions map and complete ordinary rows with freshly prepared timestamps.
/// Native applies those headers and consumes the explicit empty deletion
/// list. A sparse, changed, or extra row carrying a reused generation is not
/// such a stage, even if its versions map alone claims to be unchanged.
fn prove_identical_ordinary_stage(active: &RowGroups<'_>, staged: &RowGroups<'_>) -> Result<()> {
    let deleted = ibcmd_restructure::service_cache::configuration_rows::DELETED;
    ensure!(
        !active.contains_key(deleted) && active.len().checked_add(1) == Some(staged.len()),
        "staged generation reuses an active generation without a complete identical inventory"
    );
    let removal = logical_row(staged, deleted)
        .context("same-generation stage has no explicit deletion list")?;
    let removal = inflate_complete_row(&removal).context("same-generation deletion list")?;
    ensure!(
        ibcmd_module_blob::parse_deleted_plain(&removal)?.is_empty(),
        "same-generation stage has a nonempty deletion list"
    );
    for (name, before) in active {
        let after = staged
            .get(name)
            .context("same-generation stage omitted an active row")?;
        ensure!(
            before.len() == after.len()
                && before.iter().all(|(part, previous)| {
                    after.get(part).is_some_and(|next| {
                        previous.name == next.name
                            && previous.attributes == next.attributes
                            && previous.data_size == next.data_size
                            && previous.bytes == next.bytes
                    })
                }),
            "same-generation stage changed stored data or non-clock headers for {name}"
        );
    }
    Ok(())
}

impl ConfigurationSnapshot {
    /// Validate initial/applied state, without admitting any schema mutation.
    pub fn validate(&self) -> Result<ConfigurationState> {
        let config = group_rows("Config", &self.active)?;
        let staged = group_rows("ConfigSave", &self.staged)?;
        let params = group_rows("Params", &self.params)?;
        group_rows("Files", &self.files)?;
        self.validate_schema()?;
        let active = if config.is_empty() {
            ActiveConfiguration::Uninitialized
        } else {
            ActiveConfiguration::Applied(read_versions(&config, "Config")?)
        };
        let config_marker = logical_row(&config, "dynamicallyupdated");
        let params_marker = logical_row(&params, "dynamicallyupdated");
        let history = parse_dynamic_history(config_marker.as_deref(), params_marker.as_deref())?;
        if let ActiveConfiguration::Applied(ordinary) = &active {
            ensure!(
                history
                    .ordinary
                    .is_none_or(|generation| generation == ordinary.generation),
                "dynamic history names a different ordinary generation"
            );
        } else {
            ensure!(
                config_marker.is_none() && params_marker.is_none(),
                "uninitialized Config carries dynamic history"
            );
        }
        let staged = if staged.is_empty() {
            None
        } else {
            let versions = read_versions(&staged, "ConfigSave")?;
            if let ActiveConfiguration::Applied(ordinary) = &active {
                ensure!(
                    !history.generations.contains(&versions.generation),
                    "staged generation reuses an active generation"
                );
                if ordinary.generation == versions.generation {
                    ensure!(
                        config_marker.is_none() && params_marker.is_none() && ordinary == &versions,
                        "staged generation reuses an active generation with a changed history or versions map"
                    );
                    prove_identical_ordinary_stage(&config, &staged)?;
                }
            } else {
                let root = logical_row(&staged, "root")
                    .context("first application needs ConfigSave.root")?;
                ensure!(
                    logical_row(&staged, "version").is_some(),
                    "first application needs ConfigSave.version"
                );
                let owner = configuration_uuid(&root)?;
                ensure!(
                    uuid::Uuid::parse_str(&owner).is_ok(),
                    "root names no valid configuration UUID"
                );
                ensure!(
                    staged.contains_key(&owner),
                    "first application needs the root configuration descriptor {owner}"
                );
            }
            Some(versions)
        };
        Ok(ConfigurationState { active, staged })
    }

    fn validate_schema(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        let mut main = None;
        for row in &self.schema_storage {
            ensure!(ids.insert(row.id), "duplicate SchemaStorage id {}", row.id);
            let state = storage::SchemaStorageRow {
                schema_id: row.id,
                status: row.status,
                current_schema: row.current_schema.clone(),
                new_gen_created: row.new_generation_created.clone(),
                new_gen_dropped: row.new_generation_dropped.clone(),
            };
            ensure!(
                state.is_idle(),
                "SchemaStorage {} has an unfinished generation",
                row.id
            );
            // Parse each schema as well as comparing bytes: two identical
            // damaged copies must not be mistaken for a settled schema.
            crate::restructure::schema::DbSchema::parse(&row.current_schema)?;
            if row.id == 0 {
                main = Some(row);
            }
        }
        let Some(main) = main else {
            bail!("SchemaStorage has no main configuration");
        };
        ensure!(
            main.current_schema == self.published_schema,
            "DBSchema differs from SchemaStorage main schema"
        );
        Ok(())
    }

    /// Stable identity of every physical input in this snapshot. Row order
    /// in a query is immaterial; key casing, headers and representations are
    /// not. Length framing prevents concatenation ambiguities.
    pub fn fingerprint(&self) -> Result<[u8; 32]> {
        let mut hash = Sha256::new();
        frame(&mut hash, b"ibcmd-configuration-snapshot-v1");
        for (table, rows) in [
            ("Config", &self.active),
            ("ConfigSave", &self.staged),
            ("Params", &self.params),
            ("Files", &self.files),
        ] {
            let groups = group_rows(table, rows)?;
            frame(&mut hash, table.as_bytes());
            hash.update(u64::try_from(rows.len())?.to_le_bytes());
            for parts in groups.values() {
                for row in parts.values() {
                    frame(&mut hash, row.name.as_bytes());
                    hash.update(row.part.to_le_bytes());
                    timestamp(&mut hash, &row.creation);
                    timestamp(&mut hash, &row.modified);
                    hash.update(row.attributes.to_le_bytes());
                    hash.update(row.data_size.to_le_bytes());
                    frame(&mut hash, &row.bytes);
                }
            }
        }
        frame(&mut hash, &self.published_schema);
        let mut states: Vec<_> = self.schema_storage.iter().collect();
        states.sort_by_key(|row| row.id);
        ensure!(
            states.windows(2).all(|pair| pair[0].id != pair[1].id),
            "duplicate SchemaStorage id"
        );
        hash.update(u64::try_from(states.len())?.to_le_bytes());
        for row in states {
            hash.update(row.id.to_le_bytes());
            hash.update(row.status.to_le_bytes());
            frame(&mut hash, &row.current_schema);
            frame(&mut hash, &row.new_generation_created);
            frame(&mut hash, &row.new_generation_dropped);
        }
        Ok(hash.finalize().into())
    }
}

fn frame(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

fn timestamp(hash: &mut Sha256, value: &StoredTimestamp) {
    match value {
        StoredTimestamp::File(bytes) => {
            hash.update([0]);
            frame(hash, bytes);
        }
        StoredTimestamp::SqlServer(text) => {
            hash.update([1]);
            frame(hash, text.as_bytes());
        }
        StoredTimestamp::PostgreSql(text) => {
            hash.update([2]);
            frame(hash, text.as_bytes());
        }
    }
}
