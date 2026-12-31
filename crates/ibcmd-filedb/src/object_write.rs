//! Physical preparation in the 8.5.4 object tables. Select the active store
//! on the same locked descriptor used for staging and publication.

mod objects;
#[cfg(test)]
mod tests;
mod tree;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;

use ibcmd_core::storage::MAX_STORAGE_PAYLOAD_BYTES;
use ibcmd_restructure::configuration_service::CompatibilityMode;
use uuid::Uuid;

use self::objects::{Inventory, Kind, Store};
use crate::config_storage::{self, BLOBS, BLOCKS, GENERATIONS, REFS};
use crate::error::corrupt;
use crate::object::Object;
use crate::{
    Cell, ConfigStorage, Error, FieldKind, Mutation, Result, Row, Table, WriteSession, config,
    general,
};

type Oid = [u8; 20];

/// One complete logical CONFIGSAVE row, with all parts joined. The optional
/// UUID is a CF file version, never an object address.
#[derive(Debug)]
pub struct ObjectConfigRow {
    pub name: String,
    pub binary: Vec<u8>,
    pub version: Option<Uuid>,
}

/// CF loads supply a new config/versions tree. XML imports retain the
/// current tree, independently of the incoming classic inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectConfigSource {
    Import,
    CfLoad,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PreparedGeneration {
    /// The config subtree, as reported by generation-id.
    pub generation: String,
    /// The root tree stored in GENID.
    pub genid: [u8; 20],
    pub commit: [u8; 20],
    pub objects_appended: usize,
    pub generation_appended: bool,
    /// Physical CONFIGSAVE counts, including rows retained after conversion.
    pub rows_before: usize,
    pub rows_after: usize,
    pub backup: std::path::PathBuf,
    /// Only the measured first transitions can use the classic planner.
    pub requires_native_apply: bool,
}

fn refused(message: impl Into<String>) -> Error {
    Error::Refused(message.into())
}

fn packed_limit(size: usize) -> Result<()> {
    // Both counters are N20, but inline DATA has a four-byte length.
    u32::try_from(size).map_err(|_| refused("PACKED exceeds the inline DATA length"))?;
    payload_limit("PACKED", size)
}

fn unpacked_limit(size: usize) -> Result<()> {
    payload_limit("UNPACKED", size)
}

fn payload_limit(field: &str, size: usize) -> Result<()> {
    if size > MAX_STORAGE_PAYLOAD_BYTES {
        return Err(refused(format!(
            "{field} {size} exceeds the storage payload limit of {MAX_STORAGE_PAYLOAD_BYTES} bytes"
        )));
    }
    Ok(())
}

fn hex(id: &Oid) -> String {
    let mut value = String::with_capacity(40);
    for byte in id {
        write!(value, "{byte:02x}").expect("writing to a String");
    }
    value
}

fn oid(bytes: &[u8]) -> Result<Oid> {
    bytes.try_into().map_err(|_| corrupt("invalid OID"))
}

fn layout(
    table: &Table,
    fields: &[(&str, FieldKind, u32)],
    indexes: &[(bool, &[&str])],
) -> Result<()> {
    general::validate_table(table)?;
    if table.fields.len() != fields.len()
        || table
            .fields
            .iter()
            .zip(fields)
            .any(|(f, &(name, kind, len))| {
                f.name != name
                    || f.kind != kind
                    || f.length != len
                    || f.precision != 0
                    || f.case_insensitive != (name == "REF")
                    || f.nullable != (table.name == BLOBS && name == "DATA")
            })
        || table.indexes.len() != indexes.len()
        || table
            .indexes
            .iter()
            .zip(indexes)
            .any(|(ix, &(unique, names))| {
                ix.unique != unique
                    || !ix
                        .fields
                        .iter()
                        .map(|f| f.name.as_str())
                        .eq(names.iter().copied())
            })
        || table.records_page == 0
        || table.index_page == 0
        || (table.blob_page != 0) != matches!(table.name.as_str(), BLOBS | BLOCKS)
    {
        return Err(refused(format!("unsupported {} layout", table.name)));
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Generation {
    root: Oid,
    parent: Oid,
    prepared: bool,
    commit: Oid,
}

impl Generation {
    fn read(row: &[Cell]) -> Result<Self> {
        let [
            Cell::Binary(root),
            Cell::Binary(parent),
            Cell::Number(kind),
            Cell::Binary(commit),
        ] = row
        else {
            return Err(corrupt("invalid generation row"));
        };
        Ok(Self {
            root: oid(root)?,
            parent: oid(parent)?,
            prepared: match kind.as_str() {
                "1" => true,
                "3" => false,
                _ => return Err(corrupt("unsupported generation KIND")),
            },
            commit: oid(commit)?,
        })
    }

    fn check(&self, store: &mut Store<'_, '_>, history: &[Generation]) -> Result<Oid> {
        let body = store.body(&self.commit, Kind::Commit)?;
        let mut prefix = format!("tree {}\n", hex(&self.root));
        if self.prepared {
            if self.parent == self.root || !history.iter().any(|g| g.root == self.parent) {
                return Err(corrupt("invalid prepared generation PARENTID"));
            }
            writeln!(prefix, "parent {}", hex(&self.parent)).expect("writing to a String");
        }
        if !body.starts_with(prefix.as_bytes()) {
            return Err(corrupt("generation differs from commit"));
        }
        let root = store.body(&self.root, Kind::Tree)?;
        match config_storage::tree(&root)?.get(b"config".as_slice()) {
            Some(&(true, config)) => Ok(config),
            _ => Err(corrupt("missing generation config tree")),
        }
    }
}

struct History {
    refs: Vec<Row>,
    main: Generation,
    database: Generation,
    generations: Vec<Generation>,
}

impl History {
    fn read(session: &mut WriteSession) -> Result<Self> {
        let generations = session
            .rows(GENERATIONS)?
            .iter()
            .map(|row| Generation::read(row))
            .collect::<Result<Vec<_>>>()?;
        let refs = session.rows(REFS)?;
        let mut main = None;
        let mut database = None;
        for row in &refs {
            let [Cell::String(name), Cell::Binary(id)] = row.as_slice() else {
                return Err(corrupt("invalid generation reference"));
            };
            let id = oid(id)?;
            let generation = generations
                .iter()
                .find(|g| g.commit == id)
                .copied()
                .ok_or_else(|| corrupt("generation reference has no commit row"))?;
            match name.as_str() {
                "main:head" if main.is_none() => main = Some(generation),
                "db:head" if database.is_none() && !generation.prepared => {
                    database = Some(generation)
                }
                _ => {
                    return Err(corrupt(
                        "unknown, duplicate or invalid generation reference",
                    ));
                }
            }
        }
        let main = main.ok_or_else(|| corrupt("missing main:head"))?;
        let database = database.ok_or_else(|| corrupt("missing db:head"))?;
        Ok(Self {
            refs,
            main,
            database,
            generations,
        })
    }

    fn prepare(&mut self, store: &mut Store<'_, '_>, root: Oid) -> Result<(Oid, Vec<Row>)> {
        let mut rows = Vec::new();
        let commit = if let Some(old) = self
            .generations
            .iter()
            .find(|g| g.prepared && g.root == root)
        {
            old.check(store, &self.generations)?;
            old.commit
        } else {
            let parent = self.main.root;
            let body = format!(
                "tree {}\nparent {}\nauthor  <> 0 +0000\ncommitter  <> 0 +0000\nencoding utf-8\n\n",
                hex(&root),
                hex(&parent)
            );
            let id = store.put(Kind::Commit, body.as_bytes())?;
            rows.push(vec![
                Cell::Binary(root.to_vec()),
                Cell::Binary(parent.to_vec()),
                Cell::Number("1".into()),
                Cell::Binary(id.to_vec()),
            ]);
            id
        };
        self.move_main(commit);
        Ok((commit, rows))
    }

    fn move_main(&mut self, commit: Oid) {
        for row in &mut self.refs {
            if let [Cell::String(name), value] = row.as_mut_slice()
                && name.as_str() == "main:head"
            {
                *value = Cell::Binary(commit.to_vec());
            }
        }
    }
}

/// A settled object generation must never enter the classic planner.
/// First publication includes the reference change with the schema changes.
#[derive(Clone, Debug)]
pub enum ObjectApplyStage {
    Settled {
        generation: String,
        rows: BTreeMap<String, Vec<u8>>,
    },
    First {
        rows: BTreeMap<String, Vec<u8>>,
        references: ObjectReferences,
    },
}

#[derive(Clone, Debug)]
pub struct ObjectReferences(Vec<Row>);

impl ObjectReferences {
    pub fn mutation(&self) -> Mutation<'_> {
        Mutation::Rows {
            table: REFS,
            rows: &self.0,
        }
    }
}

pub enum ObjectReset {
    Classic,
    Settled,
    Prepared(ObjectReferences),
}

fn preparation(
    main: &crate::ObjectConfiguration,
    history: &History,
    marker: Option<CompatibilityMode>,
) -> Result<CompatibilityMode> {
    if !history.main.prepared {
        return Err(refused("main:head is not a prepared generation"));
    }
    // A second import keeps the marker of the first. Validate its presence
    // and shape independently, then use the current main tree for apply.
    if marker.is_none() {
        return Err(refused("missing CONFIGSAVE.version for prepared main:head"));
    }
    let packed = main
        .rows
        .get("version")
        .ok_or_else(|| corrupt("missing version"))?;
    config_storage::decode_version(packed)?
        .file_mode(false)
        .map_err(|e| refused(format!("main:head/config/version: {e}")))
}

impl WriteSession {
    fn object_write_layout(&mut self) -> Result<()> {
        use FieldKind::{Binary, FixedString, Image, Numeric};
        self.validate_table_layouts(&[BLOBS, BLOCKS, GENERATIONS, REFS, "CONFIGSAVE"])?;
        let table = |name: &str| {
            self.tables
                .get(name)
                .ok_or_else(|| refused(format!("missing {name}")))
        };
        for name in ["CONFIG", "CONFIGSAVE"] {
            if config::detect_layout(table(name)?)? != config::ConfigLayout::Partitioned {
                return Err(refused("expected partitioned configuration tables"));
            }
        }
        let save = table("CONFIGSAVE")?;
        general::validate_table(save)?;
        let [index] = save.indexes.as_slice() else {
            return Err(refused("expected one CONFIGSAVE index"));
        };
        if index.unique
            || !matches!(
                index.fields.as_slice(), [name, part]
                    if name.name == "FILENAME" && name.length == config::FILE_NAME_UNITS as u32
                        && part.name == "PARTNO" && part.length == 0
            )
        {
            return Err(refused("unsupported CONFIGSAVE index"));
        }
        layout(
            table(BLOBS)?,
            &[
                ("OID", Binary, 20),
                ("TYPE", Numeric, 1),
                ("UNPACKED", Numeric, 20),
                ("PACKED", Numeric, 20),
                ("DATA", Image, 0),
            ],
            &[(true, &["OID"]), (false, &["TYPE"])],
        )?;
        layout(
            table(BLOCKS)?,
            &[
                ("OID", Binary, 20),
                ("DATAOFFSET", Numeric, 20),
                ("DATASIZE", Numeric, 10),
                ("DATA", Image, 0),
            ],
            &[(false, &["OID"])],
        )?;
        layout(
            table(GENERATIONS)?,
            &[
                ("GENID", Binary, 20),
                ("PARENTID", Binary, 20),
                ("KIND", Numeric, 1),
                ("OID", Binary, 20),
            ],
            &[(true, &["GENID", "KIND"]), (true, &["OID"])],
        )?;
        layout(
            table(REFS)?,
            &[("REF", FixedString, 256), ("OID", Binary, 20)],
            &[(true, &["REF"]), (false, &["OID"])],
        )?;
        if self.record_count(BLOCKS)? != 0 {
            return Err(refused("unsupported METADATABLOCKSTORAGE rows"));
        }
        for name in [BLOCKS, GENERATIONS, REFS] {
            self.verify_table_indexes(name)?;
        }
        Ok(())
    }

    fn saved_marker(
        &self,
        pager: &mut crate::pager::Pager<'_>,
    ) -> Result<Option<CompatibilityMode>> {
        let Some(version) =
            config_storage::table_version(pager, &self.tables["CONFIGSAVE"], &self.locale)?
        else {
            return Ok(None);
        };
        version.file_mode(true).map(Some).map_err(|e| {
            if version.file_mode(false).is_ok() {
                return refused(format!(
                    "CONFIGSAVE.version: {e}. To discard a classic create --import stage, run ibcmd-rs infobase config reset before importing again. For other layouts use native ibcmd 8.5.4."
                ));
            }
            refused(format!(
                "CONFIGSAVE.version: {e}. Preserve the staged rows and use native ibcmd 8.5.4."
            ))
        })
    }

    /// None retains the old CONFIGSAVE path for a classic store or a
    /// classic preparation hidden by an empty 8.5.4 template. An empty
    /// object stage after reset has no rows, even with a retained marker.
    pub fn first_object_apply(&mut self) -> Result<Option<ObjectApplyStage>> {
        let Some(main) = self.object_configuration(crate::ConfigHead::Main)? else {
            return Ok(None);
        };
        if main.classic_staged_rows != 0 {
            return Ok(None);
        }
        self.object_write_layout()?;
        if !main.pending && !main.database_empty {
            return Ok(Some(ObjectApplyStage::Settled {
                generation: main.generation,
                rows: main.rows,
            }));
        }
        if !main.database_empty || self.record_count("CONFIG")? != 0 {
            return Err(refused(
                "unmeasured applied object schema or retained CONFIG rows",
            ));
        }
        let mut history = History::read(self)?;
        let marker = self.saved_marker(&mut self.pager(&self.file)?)?;
        if self.record_count("CONFIGSAVE")? != usize::from(marker.is_some()) {
            return Err(refused("unclassified CONFIGSAVE rows during first apply"));
        }
        if main.pending {
            let mode = preparation(&main, &history, marker)?;
            if mode.is_future() {
                return Err(refused(format!(
                    "{} ({}) requires a platform newer than 8.5.4",
                    mode.xml_name(),
                    mode.packed()
                )));
            }
            ConfigStorage::require_measured_apply(mode.packed())?;
            history.refs.retain(
                |row| matches!(row.first(), Some(Cell::String(name)) if name == "main:head"),
            );
        } else if !main.rows.is_empty() || history.main.commit != history.database.commit {
            return Err(refused("unexpected settled object references"));
        }
        Ok(Some(ObjectApplyStage::First {
            rows: main.rows,
            references: ObjectReferences(history.refs),
        }))
    }

    /// Reset changes only main:head. In particular the marker retained by
    /// a previous reset is not evidence of another pending preparation.
    pub fn object_reset(&mut self) -> Result<ObjectReset> {
        let Some(main) = self.object_configuration(crate::ConfigHead::Main)? else {
            return Ok(ObjectReset::Classic);
        };
        if main.classic_staged_rows != 0 {
            return Ok(ObjectReset::Classic);
        }
        self.object_write_layout()?;
        let mut history = History::read(self)?;
        if !main.pending {
            return Ok(ObjectReset::Settled);
        }
        let marker = self.saved_marker(&mut self.pager(&self.file)?)?;
        preparation(&main, &history, marker)?;
        history.move_main(history.database.commit);
        Ok(ObjectReset::Prepared(ObjectReferences(history.refs)))
    }

    /// Prepare a complete main configuration in object storage. This does
    /// not change CONFIG, activate a store or create a missing database ref.
    /// Both sources require a versions inventory. Send version first to
    /// avoid spooling compressed rows during marker validation.
    pub fn prepare_object_configuration(
        self,
        source: ObjectConfigSource,
        rows: impl IntoIterator<Item = Result<ObjectConfigRow>>,
    ) -> Result<PreparedGeneration> {
        self.prepare_object_configuration_guarded(source, rows, |_| Ok(()))
    }

    /// Check the locked descriptor before reading and before publication.
    pub fn prepare_object_configuration_guarded(
        self,
        source: ObjectConfigSource,
        rows: impl IntoIterator<Item = Result<ObjectConfigRow>>,
        check: impl FnMut(&fs::Metadata) -> Result<()>,
    ) -> Result<PreparedGeneration> {
        self.prepare_objects(None, source, rows, check)
    }

    /// Bind planning and final publication to the same physical preimage.
    pub fn prepare_object_configuration_at_snapshot_guarded(
        self,
        source_identity: &str,
        source: ObjectConfigSource,
        rows: impl IntoIterator<Item = Result<ObjectConfigRow>>,
        check: impl FnMut(&fs::Metadata) -> Result<()>,
    ) -> Result<PreparedGeneration> {
        self.prepare_objects(Some(source_identity), source, rows, check)
    }

    fn prepare_objects(
        mut self,
        expected: Option<&str>,
        source: ObjectConfigSource,
        rows: impl IntoIterator<Item = Result<ObjectConfigRow>>,
        mut check: impl FnMut(&fs::Metadata) -> Result<()>,
    ) -> Result<PreparedGeneration> {
        check(&self.file.metadata()?)?;
        let source_identity = self.snapshot()?;
        if expected.is_some_and(|id| id != source_identity) {
            return Err(refused("File source snapshot changed"));
        }
        let (selected, selector) =
            config_storage::storage(&mut self.pager(&self.file)?, &self.tables, &self.locale)?;
        match selected {
            ConfigStorage::Objects => {}
            ConfigStorage::Classic => {
                return Err(refused("classic CONFIG tables are active"));
            }
            ConfigStorage::FutureObjects(mode) => {
                return Err(refused(format!(
                    "unsupported CONFIG.version mode {mode}. Use native ibcmd for that platform."
                )));
            }
        }
        self.object_write_layout()?;
        let mut history = History::read(&mut self)?;
        let mut pager = self.pager(&self.file)?;
        let existing = self.saved_marker(&mut pager)?;
        let rows_before = general::count(&mut pager, &self.tables["CONFIGSAVE"])?;
        let mut budget = self.read_budget.clone();
        let rows = rows.into_iter().map(move |row| {
            let row = row?;
            payload_limit("compressed configuration row", row.binary.len())?;
            if let Some(budget) = &mut budget {
                budget.record(row.binary.len() as u64)?;
            }
            Ok(row)
        });
        let input = tree::preflight(&mut pager, rows)?;
        if source == ObjectConfigSource::CfLoad
            && input.incoming == CompatibilityMode::ORDINARY_ONLY
        {
            return Err(refused("8.5.4 refuses CF load in mode Version8_1"));
        }
        let config_rows = general::count(&mut pager, &self.tables["CONFIG"])?;
        // Only XML replacement has a measured retained-marker rule.
        let marker_mode = match source {
            ObjectConfigSource::Import => existing.unwrap_or(input.incoming),
            ObjectConfigSource::CfLoad => {
                let initial = selector.is_none()
                    && config_rows == 0
                    && rows_before == 0
                    && existing.is_none()
                    && history.generations.len() == 1
                    && history.main.commit == history.database.commit;
                input.incoming.initial_cf_marker().filter(|_| initial).ok_or_else(|| {
                    refused(format!(
                        "unmeasured CONFIGSAVE.version for CF mode {}. Only an initial 80327 load is supported. Use native ibcmd 8.5.4.",
                        input.incoming.packed()
                    ))
                })?
            }
        };
        let requires_native_apply = selector.is_some()
            || !input.incoming.can_apply_classic()
            || rows_before != usize::from(existing.is_some())
            || config_rows != 0;
        let inventory = Inventory::open(&mut pager, &self.tables[BLOBS], self.collation)?;
        drop(pager);
        self.publish_copy(Some(&source_identity), check, |session, copy, backup| {
            let mut pager = session.pager(&*copy)?;
            let mut store = Store::new(
                &mut pager,
                &session.tables[BLOBS],
                session.collation,
                inventory,
            );
            let previous = history.main.check(&mut store, &history.generations)?;
            if history.database.commit != history.main.commit {
                history.database.check(&mut store, &history.generations)?;
            }
            let config = tree::build(&mut store, previous, source, input)?;
            let (commit, generations) = history.prepare(&mut store, config.root)?;
            let (objects_appended, pages) = store.finish()?;
            let mut appends = BTreeMap::new();
            let mut mutations = Vec::new();
            if !generations.is_empty() {
                let plan = general::append::plan(
                    &mut pager,
                    &session.tables[GENERATIONS],
                    &generations,
                    session.collation,
                )?;
                appends.insert(GENERATIONS, plan);
                mutations.push(Mutation::Append {
                    table: GENERATIONS,
                    rows: &generations,
                });
            }
            mutations.push(Mutation::Rows {
                table: REFS,
                rows: &history.refs,
            });
            // A conversion can leave an entire old preparation except for
            // version. Append just that row without loading the old blobs.
            // Reset retains the first marker, including both timestamps.
            let marker;
            let cells;
            if existing.is_none() {
                let save = &session.tables["CONFIGSAVE"];
                marker = tree::version_marker(marker_mode)?;
                if Object::open(&mut pager, save.records_page)?.len == 0 {
                    // Initialize record zero with CONFIG field defaults.
                    mutations.push(Mutation::Config {
                        table: "CONFIGSAVE",
                        rows: std::slice::from_ref(&marker),
                    });
                } else {
                    // The partitioned layout and its index were checked above.
                    cells = [vec![
                        Cell::String(marker.file_name),
                        Cell::DateTime(marker.creation),
                        Cell::DateTime(marker.modified),
                        Cell::Number(marker.attributes.to_string()),
                        Cell::Number(marker.data_size.to_string()),
                        Cell::Binary(marker.binary),
                        Cell::Number(marker.part_no.to_string()),
                    ]];
                    let plan = general::append::plan(&mut pager, save, &cells, session.collation)?;
                    appends.insert("CONFIGSAVE", plan);
                    mutations.push(Mutation::Append {
                        table: "CONFIGSAVE",
                        rows: &cells,
                    });
                }
            }
            drop(pager);
            session.write_mutation_copy(
                &mutations,
                appends,
                copy,
                backup,
                None,
                Some((BLOBS, pages)),
            )?;
            let mut pager = session.pager(&*copy)?;
            general::verify(&mut pager, &session.tables[GENERATIONS], session.collation)?;
            crate::verify_index(&mut pager, &session.tables, "CONFIGSAVE", session.collation)?;
            if session.saved_marker(&mut pager)? != Some(marker_mode) {
                return Err(corrupt(
                    "missing or incorrect CONFIGSAVE.version after append",
                ));
            }
            let rows_after = general::count(&mut pager, &session.tables["CONFIGSAVE"])?;
            if rows_after != rows_before + usize::from(existing.is_none()) {
                return Err(corrupt("unexpected CONFIGSAVE count after preparation"));
            }
            Ok(PreparedGeneration {
                rows_before,
                rows_after,
                backup: backup.to_owned(),
                requires_native_apply,
                generation: hex(&config.config),
                genid: config.root,
                commit,
                objects_appended,
                generation_appended: !generations.is_empty(),
            })
        })
    }
}
