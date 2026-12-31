//! Physical preparation in the 8.5.4 object tables. The caller owns store
//! selection. In particular a surviving main:head after classic apply does
//! not imply that the platform will read the object store.

mod objects;
#[cfg(test)]
mod tests;
mod tree;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;

use ibcmd_restructure::configuration_service::inflate_complete_row_bounded;
use uuid::Uuid;

use self::objects::{Inventory, Kind, Store};
use crate::error::corrupt;
use crate::{Cell, Error, FieldKind, Mutation, Result, Row, Table, WriteSession, config, general};

const REFS: &str = "METADATAGENERATIONREFS";
const GENERATIONS: &str = "METADATAGENERATIONS";
const BLOBS: &str = "METADATABLOBSTORAGE";
const BLOCKS: &str = "METADATABLOCKSTORAGE";
const OBJECT_FEATURE: &str = "3b294bed-fed0-4338-ba85-4a9e4d03f4ed";
// Largest observed inline value (60.8 MB, decimal). Apply the same bound
// to inflation until a separate larger body limit is evidenced.
const MAX_VALUE: usize = 60_800_000;
type Oid = [u8; 20];

/// One complete logical CONFIGSAVE row, with all parts joined. The optional
/// UUID is a CF file version, never an object address.
#[derive(Debug)]
pub struct ObjectConfigRow {
    pub name: String,
    pub binary: Vec<u8>,
    pub version: Option<Uuid>,
}

/// Only CF loads retain a config/versions tree. An import can also carry
/// classic version metadata, so UUID presence alone cannot select the format.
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
}

fn refused(message: impl Into<String>) -> Error {
    Error::Refused(message.into())
}

fn limit(size: usize) -> Result<()> {
    if size > MAX_VALUE {
        return Err(refused("value exceeds the measured 8.5.4 inline size"));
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

    fn check(&self, store: &mut Store<'_, '_>, history: &[Generation]) -> Result<()> {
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
        store.body(&self.root, Kind::Tree)?;
        Ok(())
    }
}

struct History {
    refs: Vec<Row>,
    main: Generation,
    database: Option<Generation>,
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
        if database.is_none() {
            // Classic apply removes db:head but retains the prepared main.
            let version =
                session.config_rows_named("CONFIG", &BTreeSet::from(["version".into()]))?;
            let [row] = version.as_slice() else {
                return Err(corrupt("missing db:head without classic CONFIG.version"));
            };
            if !main.prepared || row.part_no != 0 || row.data_size != row.binary.len() as u64 {
                return Err(corrupt("invalid classic apply state"));
            }
            let plain = inflate_complete_row_bounded(&row.binary, MAX_VALUE)
                .map_err(|e| corrupt(format!("CONFIG.version: {e:#}")))?;
            tree::compatibility(&plain)?;
        }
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
        for row in &mut self.refs {
            if let [Cell::String(name), value] = row.as_mut_slice()
                && name.as_str() == "main:head"
            {
                *value = Cell::Binary(commit.to_vec());
            }
        }
        Ok((commit, rows))
    }
}

impl WriteSession {
    fn object_write_layout(&mut self) -> Result<()> {
        use FieldKind::{Binary, FixedString, Image, Numeric};
        self.validate_table_layouts(&[BLOBS, BLOCKS, GENERATIONS, REFS])?;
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

    /// Prepare a complete main configuration in object storage. This does
    /// not change CONFIG, activate a store or create a missing database ref.
    pub fn prepare_object_configuration(
        self,
        source: ObjectConfigSource,
        rows: impl IntoIterator<Item = Result<ObjectConfigRow>>,
    ) -> Result<PreparedGeneration> {
        self.prepare_object_configuration_guarded(source, rows, |_| Ok(()))
    }

    /// Check the locked descriptor before reading and before publication.
    pub fn prepare_object_configuration_guarded(
        mut self,
        source: ObjectConfigSource,
        rows: impl IntoIterator<Item = Result<ObjectConfigRow>>,
        mut check: impl FnMut(&fs::Metadata) -> Result<()>,
    ) -> Result<PreparedGeneration> {
        check(&self.file.metadata()?)?;
        self.check_binding()?;
        self.object_write_layout()?;
        let mut history = History::read(&mut self)?;
        let inventory = Inventory::open(
            &mut self.pager(&self.file)?,
            &self.tables[BLOBS],
            self.collation,
        )?;
        self.publish_copy(None, check, |session, copy, backup| {
            let mut pager = session.pager(&*copy)?;
            let mut store = Store::new(
                &mut pager,
                &session.tables[BLOBS],
                session.collation,
                inventory,
            );
            history.main.check(&mut store, &history.generations)?;
            if let Some(db) = history.database
                && db.commit != history.main.commit
            {
                db.check(&mut store, &history.generations)?;
            }
            let config = tree::build(&mut store, source, rows)?;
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
            drop(pager);
            mutations.push(Mutation::Rows {
                table: REFS,
                rows: &history.refs,
            });
            mutations.push(Mutation::Config {
                table: "CONFIGSAVE",
                rows: std::slice::from_ref(&config.marker),
            });
            session.write_mutation_copy(
                &mutations,
                appends,
                copy,
                backup,
                None,
                Some((BLOBS, pages)),
            )?;
            general::verify(
                &mut session.pager(&*copy)?,
                &session.tables[GENERATIONS],
                session.collation,
            )?;
            Ok(PreparedGeneration {
                generation: hex(&config.config),
                genid: config.root,
                commit,
                objects_appended,
                generation_appended: !generations.is_empty(),
            })
        })
    }
}
