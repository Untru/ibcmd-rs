//! A file export reads one authoritative generation. Classic tables use
//! CONFIG with a completed CONFIGSAVE stage folded in. An 8.5.4 object tree
//! supplies the whole generation directly. Both become the same offline rows.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_filedb::{ConfigHead, ConfigRow, FileDb, ObjectConfiguration};

use super::offline_rows::OfflineRows;
use super::{STAGE_COMMIT_ROW, STAGE_INVENTORY_ROW, STAGE_NEW_SUFFIX};

#[cfg(feature = "test-fixtures")]
thread_local! {
    static FRESH_LOADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
#[cfg(feature = "test-fixtures")]
pub(super) fn fresh_load_count() -> usize {
    FRESH_LOADS.with(std::cell::Cell::get)
}

thread_local! {
    // Only the synchronous operation's worker reuses rows. ACTIVE and overlays
    // are still installed under each existing engine lock, never held here.
    static READ_SCOPE: std::cell::RefCell<Option<(PathBuf, Arc<OfflineRows>)>> = const { std::cell::RefCell::new(None) };
}

/// Reuse raw file-table reads within one editor operation, never across requests.
/// Begin under the engine lock. Drop BEFORE final independent inventory validation.
/// Nested scopes are refused so final validation cannot restore an older snapshot.
#[doc(hidden)]
pub struct FileDbReadScope {
    _same_thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl FileDbReadScope {
    pub fn begin(path: &Path) -> Result<Self> {
        crate::cancel::check()?;
        if READ_SCOPE.with(|scope| scope.borrow().is_some()) {
            bail!("nested file database read scopes are not supported");
        }
        let key = std::fs::canonicalize(ibcmd_filedb::data_file(path))?;
        let rows = Arc::new(load(&key)?);
        crate::cancel::check()?;
        READ_SCOPE.with(|scope| *scope.borrow_mut() = Some((key, rows)));
        Ok(Self {
            _same_thread: std::marker::PhantomData,
        })
    }
}
impl Drop for FileDbReadScope {
    fn drop(&mut self) {
        READ_SCOPE.with(|scope| {
            scope.borrow_mut().take();
        });
    }
}

/// A cache hit only for the exact physical data-file selector of this operation.
/// Another DB is read freshly and cannot replace the operation's snapshot.
pub(super) fn read_rows(path: &Path) -> Result<Arc<OfflineRows>> {
    crate::cancel::check()?;
    let key = std::fs::canonicalize(ibcmd_filedb::data_file(path))?;
    let cached = READ_SCOPE.with(|scope| {
        scope
            .borrow()
            .as_ref()
            .filter(|(source, _)| source == &key)
            .map(|(_, rows)| rows.clone())
    });
    if let Some(rows) = cached {
        crate::cancel::check()?;
        return Ok(rows);
    }
    let rows = Arc::new(load(&key)?);
    crate::cancel::check()?;
    Ok(rows)
}

#[cfg(feature = "test-fixtures")]
pub(super) fn read_scope_active() -> bool {
    READ_SCOPE.with(|scope| scope.borrow().is_some())
}

/// The applied configuration alone (CONFIG or db:head) for `config save --db`.
pub(super) fn load_stored(db_path: &Path) -> Result<OfflineRows> {
    let mut db = open(db_path)?;
    if let Some(config) = configuration(&mut db, ConfigHead::Database)? {
        return Ok(object_rows(config).0);
    }
    let config = assemble(db.config_rows("CONFIG").map_err(read_error)?, "CONFIG")?;
    Ok(OfflineRows::from_memory(
        config
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes))),
    ))
}

fn object_rows(config: ObjectConfiguration) -> (OfflineRows, BTreeSet<String>) {
    let rows = OfflineRows::from_memory(
        config
            .rows
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes))),
    )
    .with_object_generation(config.generation, config.blob_versions);
    (rows, config.names)
}

// FileDb adds storage context to errors from the read callback. Restore
// the editor's typed cancellation while the operation scope is still live.
fn read_error(error: ibcmd_filedb::Error) -> anyhow::Error {
    match crate::cancel::check() {
        Err(cancelled) => cancelled.into(),
        Ok(()) => error.into(),
    }
}

fn configuration(db: &mut FileDb, head: ConfigHead) -> Result<Option<ObjectConfiguration>> {
    let config = db.object_configuration(head).map_err(read_error)?;
    if config.as_ref().is_some_and(|c| c.classic_staged_rows > 0) {
        eprintln!(
            "[WARN] Конфигурация подготовлена в CONFIGSAVE. До применения изменений команды чтения вернут пустую конфигурацию. Выполните ibcmd-rs infobase config apply."
        );
    }
    Ok(config)
}

fn open(db_path: &Path) -> Result<FileDb> {
    FileDb::open_source(db_path, || {
        crate::cancel::check().map_err(|err| ibcmd_filedb::Error::Refused(err.to_string()))
    })
    .map_err(read_error)
    .with_context(|| format!("не удалось прочитать файловую базу {}", db_path.display()))
}

/// The configuration a file infobase publishes, as offline rows.
pub(super) fn load(db_path: &Path) -> Result<OfflineRows> {
    crate::cancel::check()?;
    #[cfg(feature = "test-fixtures")]
    FRESH_LOADS.with(|count| count.set(count.get() + 1));
    Ok(load_with_stored_names(db_path)?.0)
}

/// Effective rows read only through the caller's already locked descriptor.
pub(super) fn load_from_reader(db: &mut FileDb) -> Result<OfflineRows> {
    if let Some(config) = configuration(db, ConfigHead::Main)? {
        return Ok(object_rows(config).0);
    }
    let config = assemble(db.config_rows("CONFIG").map_err(read_error)?, "CONFIG")?;
    published_rows(db, config)
}

/// Retains the original CONFIG inventory separately from the published view:
/// a staged `deleted` row is not an unfinished operation in stored CONFIG.
pub(super) fn load_with_stored_names(db_path: &Path) -> Result<(OfflineRows, BTreeSet<String>)> {
    load_with_assembler(db_path, assemble)
}

/// Generation identity must bind the original physical DataSize census
/// before the ordinary effective view assembles rows in memory.
pub(super) fn load_generation_with_stored_names(
    db_path: &Path,
) -> Result<(OfflineRows, BTreeSet<String>)> {
    load_with_assembler(db_path, assemble_checked)
}

/// Read only the ordinary active metadata of one locked File descriptor.
/// A prepared stage is not a settled declaration inventory.
pub(super) fn load_settled_main(db_path: &Path) -> Result<(OfflineRows, BTreeSet<String>)> {
    crate::cancel::check()?;
    let mut db = open(db_path)?;
    if let Some(config) = configuration(&mut db, ConfigHead::Main)? {
        ensure!(
            !config.pending,
            "prepared main configuration is not admitted for separator inventory"
        );
        return Ok(object_rows(config));
    }
    ensure!(
        db.config_headers("CONFIGSAVE")
            .map_err(read_error)?
            .is_empty(),
        "prepared main configuration is not admitted for separator inventory"
    );
    let config = assemble_checked(db.config_rows("CONFIG").map_err(read_error)?, "CONFIG")?;
    let names = config.keys().cloned().collect();
    Ok((
        OfflineRows::from_memory(
            config
                .into_iter()
                .map(|(name, bytes)| (name, Arc::new(bytes))),
        ),
        names,
    ))
}

/// One locked descriptor supplies both complete physical main tables.
pub(super) fn load_checked_main_tables(db_path: &Path) -> Result<super::config_check::MainTables> {
    crate::cancel::check()?;
    let mut db = open(db_path)?;
    checked_tables(&mut db, false)
}

pub(super) fn load_checked_main_tables_on(
    db: &mut FileDb,
) -> Result<super::config_check::MainTables> {
    checked_tables(db, true)
}

fn checked_tables(db: &mut FileDb, settled: bool) -> Result<super::config_check::MainTables> {
    if let Some(config) = configuration(db, ConfigHead::Main)? {
        ensure!(
            !settled || !config.pending,
            "main source binding requires a settled active configuration"
        );
        // The main tree is complete. Applying a classic overlay would restore
        // files removed by a preparation and would trust stale service rows.
        return Ok((config.rows, BTreeMap::new()));
    }
    Ok((
        assemble_checked(db.config_rows("CONFIG").map_err(read_error)?, "CONFIG")?,
        assemble_checked(
            db.config_rows("CONFIGSAVE").map_err(read_error)?,
            "CONFIGSAVE",
        )?,
    ))
}

type Assemble = fn(Vec<ConfigRow>, &str) -> Result<BTreeMap<String, Vec<u8>>>;

fn load_with_assembler(
    db_path: &Path,
    assemble: Assemble,
) -> Result<(OfflineRows, BTreeSet<String>)> {
    let mut db = open(db_path)?;
    if let Some(config) = configuration(&mut db, ConfigHead::Main)? {
        return Ok(object_rows(config));
    }
    let config = assemble(db.config_rows("CONFIG").map_err(read_error)?, "CONFIG")?;
    let stored_names = config.keys().cloned().collect();
    let published = published_rows_with_assembler(&mut db, config, assemble)?;
    Ok((published, stored_names))
}

fn published_rows(db: &mut FileDb, config: BTreeMap<String, Vec<u8>>) -> Result<OfflineRows> {
    published_rows_with_assembler(db, config, assemble)
}

fn published_rows_with_assembler(
    db: &mut FileDb,
    config: BTreeMap<String, Vec<u8>>,
    assemble: Assemble,
) -> Result<OfflineRows> {
    let saved_names: BTreeSet<String> = db
        .config_headers("CONFIGSAVE")
        .map_err(read_error)?
        .into_iter()
        .map(|row| row.file_name)
        .collect();
    publish(config, &saved_names, || {
        assemble(
            db.config_rows("CONFIGSAVE").map_err(read_error)?,
            "CONFIGSAVE",
        )
    })
}

/// The configuration a database publishes from its `CONFIG` rows and the
/// names `CONFIGSAVE` holds: a completed stage (its `versions` row, no
/// marker of an unfinished import or apply, every staged row listed) is
/// published over `CONFIG`, as the platform's export publishes it; anything
/// else leaves `CONFIG` alone. `staged` reads the `CONFIGSAVE` rows, only
/// when they are published.
pub(super) fn publish(
    config: BTreeMap<String, Vec<u8>>,
    saved_names: &BTreeSet<String>,
    staged: impl FnOnce() -> Result<BTreeMap<String, Vec<u8>>>,
) -> Result<OfflineRows> {
    let stored = OfflineRows::from_memory(
        config
            .iter()
            .map(|(name, bytes)| (name.clone(), Arc::new(bytes.clone()))),
    );
    if saved_names.is_empty() {
        return Ok(stored);
    }
    let unfinished = saved_names.contains(STAGE_COMMIT_ROW)
        || saved_names
            .iter()
            .any(|name| name.ends_with(STAGE_NEW_SUFFIX));
    if !saved_names.contains(STAGE_INVENTORY_ROW) || unfinished {
        eprintln!(
            "CONFIGSAVE holds no complete stage (no `versions` row, or the markers of an unfinished import or apply); the export publishes the CONFIG table"
        );
        return Ok(stored);
    }
    let staged = staged()?;
    let versions = staged
        .get(STAGE_INVENTORY_ROW)
        .ok_or_else(|| anyhow!("CONFIGSAVE has a `versions` header but no row"))?;
    // As for a SQL database: a staged row its own `versions` does not list
    // means the stage is not one this reads.
    let published = config.keys().chain(staged.keys()).map(String::as_str);
    match super::config_dump_info::unlisted_entries(versions, published) {
        Ok(unlisted) if unlisted.is_disjoint(saved_names) => stored.with_staged(
            staged
                .into_iter()
                .map(|(name, bytes)| (name, Arc::new(bytes))),
            &[],
        ),
        Ok(_) => {
            eprintln!(
                "CONFIGSAVE holds rows its `versions` does not list; the export publishes the CONFIG table"
            );
            Ok(stored)
        }
        Err(error) => {
            eprintln!(
                "CONFIGSAVE `versions` cannot be read ({error:#}); the export publishes the CONFIG table"
            );
            Ok(stored)
        }
    }
}

/// The `CONFIG` table of a file infobase, the base an import stages over.
#[doc(hidden)]
pub struct FileInfobaseConfig {
    /// The configuration it publishes (an online generation's aliases under
    /// their plain names): name -> stored bytes.
    pub published: BTreeMap<String, Vec<u8>>,
    /// Every row name it stores.
    pub stored_names: BTreeSet<String>,
}

/// The `CONFIG` rows of a file infobase as an import stages over them; a table
/// holding the markers of an operation the platform did not finish is
/// refused, as `config save` refuses it.
#[doc(hidden)]
pub fn file_infobase_config(rows: Vec<ConfigRow>) -> Result<FileInfobaseConfig> {
    let config = assemble(rows, "CONFIG")?;
    super::config_save::refuse_unfinished_operation(config.keys().map(String::as_str))?;
    let stored_names = config.keys().cloned().collect();
    let published = OfflineRows::from_memory(
        config
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes))),
    )
    .with_staged(Vec::<(String, Arc<Vec<u8>>)>::new(), &[])?
    .into_rows()?;
    Ok(FileInfobaseConfig {
        published,
        stored_names,
    })
}

/// Effective import base read through one locked write session. Incomplete or
/// unrecognised staging is refused, never silently discarded by a partial import.
#[doc(hidden)]
pub fn file_infobase_effective(
    config: Vec<ConfigRow>,
    saved: Vec<ConfigRow>,
) -> Result<FileInfobaseConfig> {
    let target = file_infobase_config(config)?;
    if saved.is_empty() {
        return Ok(target);
    }
    let mut staged = assemble(saved, "CONFIGSAVE")?;
    if !staged.contains_key(STAGE_INVENTORY_ROW)
        || staged.contains_key(STAGE_COMMIT_ROW)
        || staged.keys().any(|name| name.ends_with(STAGE_NEW_SUFFIX))
    {
        bail!("CONFIGSAVE is incomplete; partial import refused before writes");
    }
    if staged
        .get("deleted")
        .is_some_and(|bytes| ibcmd_module_blob::deleted_row(&[]).ok().as_ref() != Some(bytes))
    {
        bail!(
            "partial import over staged deletions is not supported; apply the existing stage first"
        );
    }
    let unlisted = super::config_dump_info::unlisted_entries(
        &staged[STAGE_INVENTORY_ROW],
        target
            .published
            .keys()
            .chain(staged.keys())
            .map(String::as_str),
    )?;
    if staged.keys().any(|name| unlisted.contains(name)) {
        bail!("CONFIGSAVE has rows absent from versions; partial import refused before writes");
    }
    staged.remove("deleted");
    let mut published =
        OfflineRows::from_memory(target.published.into_iter().map(|(n, b)| (n, Arc::new(b))))
            .with_staged(staged.into_iter().map(|(n, b)| (n, Arc::new(b))), &[])?
            .into_rows()?;
    published.remove("deleted");
    super::config_dump_info::validate_effective_inventory(
        &published[STAGE_INVENTORY_ROW],
        &published.keys().cloned().collect(),
    )?;
    Ok(FileInfobaseConfig {
        published,
        stored_names: target.stored_names,
    })
}

/// Resolve adopted references from the same locked descriptor as the
/// extension registry/CAS. No second open may drop its POSIX record lock.
#[doc(hidden)]
pub fn file_extension_base_provider(
    db: &mut FileDb,
    version: crate::legacy_version::InfobaseConfigSourceVersion,
) -> Result<super::extension::BaseIndexProvider> {
    use ibcmd_core::storage::{MAX_STORAGE_ENTRIES, MAX_STORAGE_IMAGE_RETAINED_BYTES};
    let published = if let Some(config) = db.object_base_descriptors().map_err(read_error)? {
        ensure!(
            config.names.len() <= MAX_STORAGE_ENTRIES
                && config
                    .rows
                    .values()
                    .try_fold(MAX_STORAGE_IMAGE_RETAINED_BYTES, |budget, bytes| budget
                        .checked_sub(bytes.len()))
                    .is_some(),
            "file base metadata exceeds the storage budget"
        );
        config.rows
    } else {
        let rows = db
            .config_rows_bounded(
                "CONFIG",
                MAX_STORAGE_IMAGE_RETAINED_BYTES as u64,
                MAX_STORAGE_ENTRIES,
            )
            .map_err(read_error)?;
        file_infobase_config(rows)?.published
    };
    file_extension_base_from_rows(published, version)
}

/// The applied descriptor set after the extension reader checked a pending apply.
#[doc(hidden)]
pub fn file_extension_base_from_rows(
    published: BTreeMap<String, Vec<u8>>,
    version: crate::legacy_version::InfobaseConfigSourceVersion,
) -> Result<super::extension::BaseIndexProvider> {
    let rows = published
        .into_iter()
        .filter(|(name, _)| !name.contains('.'))
        .map(|(file_name, bytes)| {
            Ok(super::ConfigRow {
                file_name,
                part_no: 0,
                data_size: i64::try_from(bytes.len())?,
                #[cfg(test)]
                binary_hex: super::encode_hex_lower(&bytes),
                #[cfg(not(test))]
                binary_hex: String::new(),
                #[cfg(not(test))]
                binary: Some(bytes),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let indexes = file_extension_base_indexes(&rows, version)?;
    Ok(Arc::new(move || Some(indexes.clone())))
}

fn file_extension_base_indexes(
    rows: &[super::ConfigRow],
    version: crate::legacy_version::InfobaseConfigSourceVersion,
) -> Result<super::extension::ResolvedIndexes> {
    check_file_base_metadata_budget(rows, 64 * 1024 * 1024, 256 * 1024 * 1024)?;
    Ok(super::extension::base_indexes_from_rows(rows, version))
}

// The index builder inflates this immutable input. Count its output with a
// fixed buffer first, bounding each allocation and all retained metadata text.
fn check_file_base_metadata_budget(
    rows: &[super::ConfigRow],
    per_row: usize,
    aggregate: usize,
) -> Result<()> {
    use std::io::Read;
    let mut total = 0usize;
    let mut buffer = [0u8; 16 * 1024];
    for row in rows.iter().filter(|row| !row.file_name.contains('.')) {
        let packed = row.binary_bytes()?;
        let allowed = per_row.min(aggregate.saturating_sub(total));
        let mut decoder =
            flate2::read::DeflateDecoder::new(packed.as_ref()).take(allowed as u64 + 1);
        let mut count = 0usize;
        loop {
            let read = match decoder.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            count += read;
            if count > allowed {
                bail!(
                    "file base metadata {:?} exceeds the inflation budget",
                    row.file_name
                );
            }
        }
        total += count;
    }
    Ok(())
}

/// Stored rows by name, each assembled from its parts in order.
fn assemble(rows: Vec<ConfigRow>, table: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    assemble_parts(
        rows.into_iter()
            .map(|row| (row.file_name, row.part_no, row.binary)),
        table,
    )
}

fn assemble_checked(rows: Vec<ConfigRow>, table: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut lengths = BTreeMap::<String, (u64, u64)>::new();
    let mut folded = BTreeMap::<String, String>::new();
    for row in &rows {
        crate::cancel::check()?;
        if let Some(name) = folded.insert(row.file_name.to_lowercase(), row.file_name.clone()) {
            ensure!(name == row.file_name, "{table}: aliased stored row names");
        }
        let (declared, actual) = lengths
            .entry(row.file_name.clone())
            .or_insert((row.data_size, 0));
        ensure!(
            *declared == row.data_size,
            "{table}: conflicting DataSize for {}",
            row.file_name
        );
        *actual = actual
            .checked_add(u64::try_from(row.binary.len())?)
            .context("stored row length overflow")?;
    }
    for (name, (declared, actual)) in lengths {
        ensure!(
            declared == actual,
            "{table}: DataSize differs from assembled length for {name}"
        );
    }
    assemble(rows, table)
}

/// The rows of a configuration table by name, each with its parts joined in
/// part order; a part stored twice or a gap in the parts is refused.
pub(super) fn assemble_parts(
    rows: impl IntoIterator<Item = (String, u32, Vec<u8>)>,
    table: &str,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut parts = BTreeMap::<String, BTreeMap<u32, Vec<u8>>>::new();
    for (file_name, part_no, binary) in rows {
        if parts
            .entry(file_name.clone())
            .or_default()
            .insert(part_no, binary)
            .is_some()
        {
            bail!("{table}: строка {file_name} часть {part_no} записана дважды");
        }
    }
    parts
        .into_iter()
        .map(|(name, parts)| {
            for (expected, part_no) in parts.keys().enumerate() {
                if *part_no as usize != expected {
                    bail!("{table}: у строки {name} часть {part_no} на месте части {expected}");
                }
            }
            Ok((name, parts.into_values().flatten().collect()))
        })
        .collect()
}

#[cfg(test)]
mod extension_base_budget_tests {
    use super::*;
    use std::io::Read;

    fn row(name: &str, bytes: &[u8]) -> super::super::ConfigRow {
        let packed = ibcmd_module_blob::deflate_raw(bytes).unwrap();
        super::super::ConfigRow {
            file_name: name.into(),
            part_no: 0,
            data_size: packed.len() as i64,
            binary_hex: super::super::encode_hex_lower(&packed),
        }
    }

    #[test]
    fn file_base_metadata_budgets_count_each_row_and_the_aggregate() {
        let rows = [row("first", &[b'x'; 6]), row("second", &[b'y'; 6])];
        assert!(check_file_base_metadata_budget(&rows, 6, 12).is_ok());
        assert!(check_file_base_metadata_budget(&rows, 5, 12).is_err());
        assert!(check_file_base_metadata_budget(&rows, 6, 11).is_err());
    }

    #[test]
    fn file_extension_base_index_refuses_oversize_inflation_before_indexing() {
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::copy(
            &mut std::io::repeat(b'x').take(64 * 1024 * 1024 + 1),
            &mut encoder,
        )
        .unwrap();
        let packed = encoder.finish().unwrap();
        let rows = [super::super::ConfigRow {
            file_name: "metadata".into(),
            part_no: 0,
            data_size: packed.len() as i64,
            binary_hex: super::super::encode_hex_lower(&packed),
        }];
        assert!(
            file_extension_base_indexes(
                &rows,
                crate::legacy_version::InfobaseConfigSourceVersion::V2_20
            )
            .is_err(),
            "oversize inflated file metadata was accepted by the base index provider"
        );
    }
}

#[cfg(test)]
mod generation_assembly_tests {
    use super::*;
    use ibcmd_filedb::Timestamp;

    #[test]
    fn generation_id_checks_original_file_data_sizes_before_flattening() {
        let part = |name: &str, part_no, data_size, bytes: &[u8]| ConfigRow {
            file_name: name.into(),
            part_no,
            data_size,
            binary: bytes.to_vec(),
            creation: Timestamp([0; 7]),
            modified: Timestamp([0; 7]),
            attributes: 0,
        };
        assert_eq!(
            assemble_checked(
                vec![part("a", 1, 3, &[2]), part("a", 0, 3, &[0, 1])],
                "synthetic"
            )
            .unwrap()["a"],
            [0, 1, 2]
        );
        for bad in [
            vec![part("a", 0, 4, &[0])],
            vec![part("a", 0, 2, &[0]), part("a", 1, 3, &[1])],
            vec![part("a", 1, 1, &[0])],
            vec![part("a", 0, 1, &[0]), part("A", 0, 1, &[1])],
        ] {
            assert!(assemble_checked(bad, "synthetic").is_err());
        }
    }
}
