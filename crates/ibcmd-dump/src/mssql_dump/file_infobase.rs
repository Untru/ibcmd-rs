//! The export of a file infobase (`--db-path`, #373): the rows of its
//! `CONFIG` table, with a completed import stage of `CONFIGSAVE` folded in the
//! way the platform's export publishes it, become the offline rows that every
//! read of the export answers from. The 1Cv8.1CD format itself is
//! `ibcmd-filedb`'s.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_filedb::{ConfigRow, FileDb};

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

/// The `CONFIG` table of a file infobase alone, as offline rows: the
/// database configuration (`config save --db`).
pub(super) fn load_stored(db_path: &Path) -> Result<OfflineRows> {
    let mut db = open(db_path)?;
    let config = assemble(
        db.config_rows("CONFIG").map_err(|err| anyhow!("{err}"))?,
        "CONFIG",
    )?;
    Ok(OfflineRows::from_memory(
        config
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes))),
    ))
}

fn open(db_path: &Path) -> Result<FileDb> {
    FileDb::open(db_path)
        .map_err(|err| anyhow!("{err}"))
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
    let config = assemble(
        db.config_rows("CONFIG").map_err(|err| anyhow!("{err}"))?,
        "CONFIG",
    )?;
    published_rows(db, config)
}

/// Retains the original CONFIG inventory separately from the published view:
/// a staged `deleted` row is not an unfinished operation in stored CONFIG.
pub(super) fn load_with_stored_names(db_path: &Path) -> Result<(OfflineRows, BTreeSet<String>)> {
    let mut db = open(db_path)?;
    let config = assemble(
        db.config_rows("CONFIG").map_err(|err| anyhow!("{err}"))?,
        "CONFIG",
    )?;
    let stored_names = config.keys().cloned().collect();
    let published = published_rows(&mut db, config)?;
    Ok((published, stored_names))
}

fn published_rows(db: &mut FileDb, config: BTreeMap<String, Vec<u8>>) -> Result<OfflineRows> {
    let saved_names: BTreeSet<String> = db
        .config_headers("CONFIGSAVE")
        .map_err(|err| anyhow!("{err}"))?
        .into_iter()
        .map(|row| row.file_name)
        .collect();
    publish(config, &saved_names, || {
        assemble(
            db.config_rows("CONFIGSAVE")
                .map_err(|err| anyhow!("{err}"))?,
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
        return Ok(stored.with_empty_saved_census());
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
    /// The active descriptor preimage before folding in pending CONFIGSAVE.
    /// None means `published` is itself the active image.
    pub retained_attribute_preimage: Option<BTreeMap<String, Vec<u8>>>,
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
        retained_attribute_preimage: None,
    })
}

/// Effective import base read through one locked write session. Incomplete or
/// unrecognised staging is refused, never silently discarded by a partial import.
#[doc(hidden)]
pub fn file_infobase_effective(
    config: Vec<ConfigRow>,
    saved: Vec<ConfigRow>,
) -> Result<FileInfobaseConfig> {
    effective_import_base(config, saved, false)
}

/// The native selected-file command accumulates proven physical row deletions
/// from an earlier stage as well as additions/updates. Editor admission keeps
/// its deliberately narrower confirmation contract.
#[doc(hidden)]
pub fn file_infobase_effective_selected(
    config: Vec<ConfigRow>,
    saved: Vec<ConfigRow>,
) -> Result<FileInfobaseConfig> {
    effective_import_base(config, saved, true)
}

fn effective_import_base(
    config: Vec<ConfigRow>,
    saved: Vec<ConfigRow>,
    allow_deleted_rows: bool,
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
    let deleted = if let Some(bytes) = staged.get("deleted") {
        ibcmd_module_blob::parse_deleted_plain(
            &ibcmd_restructure::configuration_service::inflate_complete_row(bytes)?,
        )?
    } else {
        Vec::new()
    };
    if !allow_deleted_rows && !deleted.is_empty() {
        bail!(
            "partial import over staged deletions is not supported; apply the existing stage first"
        );
    }
    let mut removed = BTreeSet::new();
    let mut inline_removed = BTreeSet::new();
    for (name, flag) in deleted {
        match ibcmd_module_blob::DeletedEntryKind::from_wire(flag) {
            Some(ibcmd_module_blob::DeletedEntryKind::PhysicalRow) => ensure!(
                removed.insert(name),
                "duplicate CONFIGSAVE physical deletion"
            ),
            Some(ibcmd_module_blob::DeletedEntryKind::MetadataElement) => ensure!(
                inline_removed.insert(name),
                "duplicate CONFIGSAVE metadata deletion"
            ),
            None => bail!("unknown CONFIGSAVE deletion flag"),
        }
    }
    ensure!(
        removed.is_disjoint(&inline_removed),
        "CONFIGSAVE physical deletion aliases an inline identity"
    );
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
    ensure!(
        staged
            .keys()
            .all(|name| !removed.contains(&name.to_ascii_lowercase())),
        "CONFIGSAVE both stages and deletes a row"
    );
    let physical_removed = target
        .published
        .keys()
        .filter(|name| removed.contains(&name.to_ascii_lowercase()))
        .cloned()
        .collect::<BTreeSet<_>>();
    let omitted = target
        .published
        .keys()
        .filter(|name| unlisted.contains(*name))
        .cloned()
        .collect::<BTreeSet<_>>();
    ensure!(
        physical_removed == omitted && physical_removed.len() == removed.len(),
        "CONFIGSAVE physical deletion list differs from its effective versions inventory"
    );
    staged.remove("deleted");
    let physical_removed = physical_removed.into_iter().collect::<Vec<_>>();
    let retained_attribute_preimage =
        ibcmd_metadata_model::metadata_model::export::retained_attribute_source_rows(
            &target.published,
        )?;
    let mut published =
        OfflineRows::from_memory(target.published.into_iter().map(|(n, b)| (n, Arc::new(b))))
            .with_staged(
                staged.into_iter().map(|(n, b)| (n, Arc::new(b))),
                &physical_removed,
            )?
            .into_rows()?;
    published.remove("deleted");
    super::config_dump_info::validate_effective_inventory(
        &published[STAGE_INVENTORY_ROW],
        &published.keys().cloned().collect(),
    )?;
    ensure!(
        ibcmd_metadata_model::metadata_model::export::removed_retained_direct_attribute_ids(
            &retained_attribute_preimage,
            &published
        )? == inline_removed,
        "CONFIGSAVE inline deletion list differs from its actual published descriptor preimage"
    );
    Ok(FileInfobaseConfig {
        published,
        stored_names: target.stored_names,
        retained_attribute_preimage: Some(retained_attribute_preimage),
    })
}

/// Resolve adopted references from the same locked descriptor as the
/// extension registry/CAS. No second open may drop its POSIX record lock.
#[doc(hidden)]
pub fn file_extension_base_provider(
    db: &mut FileDb,
    version: crate::legacy_version::InfobaseConfigSourceVersion,
) -> Result<super::extension::BaseIndexProvider> {
    let rows = db.config_rows_bounded(
        "CONFIG",
        ibcmd_core::storage::MAX_STORAGE_IMAGE_RETAINED_BYTES as u64,
        ibcmd_core::storage::MAX_STORAGE_ENTRIES,
    )?;
    let config = file_infobase_config(rows)?;
    let rows = config
        .published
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

/// Complete settled main metadata graph for ordinary active extension export.
/// The caller retains the same locked FileDb through bundle publication.
/// Only descriptor/service payloads are read from CONFIG, and every logical
/// row, physical part and reference graph used by the provider is checked.
#[doc(hidden)]
pub fn file_extension_active_base_provider(
    db: &mut FileDb,
) -> Result<super::extension::BaseIndexProvider> {
    file_extension_active_base_from_headers(db.config_headers("CONFIG")?, |names| {
        Ok(db.config_rows_named("CONFIG", names)?)
    })
}

/// Complete active base metadata from the descriptor holding the write lock.
#[doc(hidden)]
pub fn file_extension_active_base_provider_for_write(
    db: &mut ibcmd_filedb::WriteSession,
) -> Result<super::extension::BaseIndexProvider> {
    file_extension_active_base_from_headers(db.config_headers("CONFIG")?, |names| {
        Ok(db.config_rows_named("CONFIG", names)?)
    })
}

fn file_extension_active_base_from_headers(
    headers: Vec<ibcmd_filedb::ConfigRow>,
    mut read_named: impl FnMut(&BTreeSet<String>) -> Result<Vec<ibcmd_filedb::ConfigRow>>,
) -> Result<super::extension::BaseIndexProvider> {
    use super::config_check::{Part, assemble, descriptor_graph};
    use ibcmd_restructure::{
        configuration_service::{inflate_complete_row, parse_version_plain, parse_versions_plain},
        service_cache::configuration_rows as service,
    };
    let mut names = BTreeSet::new();
    let mut spellings = BTreeMap::new();
    let mut parts = BTreeSet::new();
    for row in headers {
        crate::cancel::check()?;
        ensure!(!row.file_name.is_empty(), "empty base Config name");
        let folded = row.file_name.to_ascii_lowercase();
        let spelling = spellings
            .entry(folded)
            .or_insert_with(|| row.file_name.clone());
        ensure!(
            spelling.as_str() == row.file_name.as_str()
                && parts.insert((row.file_name.clone(), row.part_no)),
            "ambiguous base Config row or physical part"
        );
        if !super::dynamic_generation::is_dynamic_generation_alias(&row.file_name) {
            names.insert(row.file_name);
        }
    }
    let folded = spellings.into_keys().collect::<BTreeSet<_>>();
    super::config_save::validate_reset_inventory(&folded, &BTreeSet::new(), None)?;
    if names.is_empty() {
        ensure!(
            folded.is_empty(),
            "base Config contains only historical aliases"
        );
        return Ok(Arc::new(|| {
            Some(super::extension::ResolvedIndexes::default())
        }));
    }
    let selected = names
        .iter()
        .filter(|name| !name.contains('.'))
        .cloned()
        .collect::<BTreeSet<_>>();
    ensure!(
        !selected.is_empty(),
        "base Config is missing its descriptor and service rows"
    );
    let physical = read_named(&selected)?;
    let mut selected_parts = Vec::new();
    selected_parts.try_reserve_exact(physical.len())?;
    for row in physical {
        crate::cancel::check()?;
        ensure!(
            row.attributes == 0 && selected.contains(&row.file_name),
            "unclassified base Config descriptor part"
        );
        selected_parts.push(Part::from(row));
    }
    let mut rows = assemble(selected_parts)?;
    ensure!(
        rows.keys().eq(selected.iter()),
        "incomplete base Config row census"
    );
    let versions = rows
        .get(service::VERSIONS)
        .context("base Config has no versions row")?;
    super::config_dump_info::validate_effective_inventory(versions, &names)?;
    parse_versions_plain(&inflate_complete_row(versions)?)?;
    parse_version_plain(&inflate_complete_row(
        rows.get(service::VERSION)
            .context("base Config has no version row")?,
    )?)?;
    let (base_version, ids) = descriptor_graph(&rows)?;
    let mut descriptors = Vec::new();
    descriptors.try_reserve_exact(ids.len())?;
    for id in ids {
        let bytes = rows.remove(&id).context("base descriptor is missing")?;
        descriptors.push(super::config_row_from_binary(super::BinaryConfigRow {
            file_name: id,
            part_no: 0,
            data_size: i64::try_from(bytes.len())?,
            binary: bytes,
        }));
    }
    ensure!(
        !rows.keys().any(|name| uuid::Uuid::parse_str(name).is_ok()),
        "base Config contains an unclassified standalone descriptor"
    );
    let indexes = super::extension::base_indexes_from_rows_checked(&descriptors, base_version)?;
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
mod effective_stage_tests {
    use super::*;
    const CONFIGURATION: &str = "6cf74b40-b0a3-49bd-bed0-7e180bff313e";
    const LANGUAGE: &str = "a6538854-b6da-4e1b-b3f1-15d24cfa84f2";

    fn packed_row(file_name: &str, binary: Vec<u8>) -> ConfigRow {
        let now = ibcmd_filedb::Timestamp::now_utc();
        ConfigRow {
            file_name: file_name.into(),
            part_no: 0,
            creation: now,
            modified: now,
            attributes: 0,
            data_size: binary.len() as u64,
            binary,
        }
    }

    fn versions(names: &[&str]) -> ConfigRow {
        let id = "00000000-0000-0000-0000-000000000001";
        let mut text = format!("{{1,{},\"\",{id}", names.len() + 6);
        for name in ["root", "version", "versions", CONFIGURATION, LANGUAGE]
            .into_iter()
            .chain(names.iter().copied())
        {
            text.push_str(&format!(",\"{name}\",{id}"));
        }
        text.push('}');
        packed_row(
            "versions",
            ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap(),
        )
    }

    fn initial() -> Vec<ConfigRow> {
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty-xml-8.3.27");
        let context = DescriptorContext::new(&base, "2.20").unwrap();
        let root_path = base.join("Configuration.xml");
        let configuration = std::fs::read(&root_path).unwrap();
        let facts = root::configuration_facts(&configuration).unwrap();
        assert_eq!(facts.uuid, CONFIGURATION);
        let lang_path = base.join("Languages/Русский.xml");
        let language = std::fs::read(&lang_path).unwrap();
        let mut result = ["version", "kept", "removed.1"]
            .into_iter()
            .map(|name| {
                packed_row(
                    name,
                    ibcmd_module_blob::deflate_raw(name.as_bytes()).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        for (name, plain) in [
            ("root", root::root_row(&facts)),
            (
                CONFIGURATION,
                compile_descriptor("Configuration", &root_path, &configuration, &context).unwrap(),
            ),
            (
                LANGUAGE,
                compile_descriptor("Language", &lang_path, &language, &context).unwrap(),
            ),
        ] {
            result.push(packed_row(
                name,
                ibcmd_module_blob::deflate_raw(&plain).unwrap(),
            ));
        }
        result.push(versions(&["kept", "removed.1"]));
        result
    }

    #[test]
    fn selected_import_accumulates_only_exact_prior_physical_deletions() {
        let row = |text: &str| {
            packed_row(
                "deleted",
                ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap(),
            )
        };
        let saved = vec![versions(&["kept"]), row("\u{feff}1,\"removed.1\",0")];
        let effective = file_infobase_effective_selected(initial(), saved.clone()).unwrap();
        assert!(effective.stored_names.contains("removed.1"));
        assert!(!effective.published.contains_key("removed.1"));
        assert!(effective.published.contains_key("kept"));
        assert!(file_infobase_effective(initial(), saved).is_err());
        for text in [
            "0",
            "1,\"removed.1\",1",
            "2,\"removed.1\",0,\"removed.1\",0",
            "1,\"kept\",0",
            "1,\"removed.1\",0,trailer",
        ] {
            assert!(
                file_infobase_effective_selected(initial(), vec![versions(&["kept"]), row(text)])
                    .is_err(),
                "{text}"
            );
        }
        assert!(file_infobase_effective_selected(initial(), vec![versions(&["kept"])]).is_err());
        assert!(
            file_infobase_effective_selected(
                initial(),
                vec![versions(&["kept", "removed.1"]), row("1,\"unknown.1\",0")]
            )
            .is_err()
        );
    }

    #[test]
    fn alternate_native_zero_deleted_compression_is_not_a_deletion() {
        use std::io::Write;
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::none());
        encoder.write_all(b"\xef\xbb\xbf0").unwrap();
        let encoded = encoder.finish().unwrap();
        assert_ne!(encoded, ibcmd_module_blob::deleted_row(&[]).unwrap());
        let saved = vec![
            versions(&["kept", "removed.1"]),
            packed_row("deleted", encoded),
        ];
        assert!(file_infobase_effective(initial(), saved).is_ok());
    }

    #[test]
    fn selected_inline_retirement_uses_active_not_already_staged_preimage() {
        use ibcmd_metadata_model::metadata_model::export::removed_retained_direct_attribute_ids;
        use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
        const FIELD: &str = "70c725c6-f28c-5078-aa6a-9abe0eac6aae";
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let base = fixtures.join("file-infobase/empty-xml-8.3.27");
        let corpus = fixtures.join("1c-fixtures/coverage/8.3.27.2214/combined/native/Catalogs");
        let configuration = std::fs::read_to_string(base.join("Configuration.xml")).unwrap().replace("</ChildObjects>", "<Catalog>CovBindingProducts</Catalog><Catalog>CovBindingUnits</Catalog></ChildObjects>");
        let products = std::fs::read_to_string(corpus.join("CovBindingProducts.xml")).unwrap();
        let start = products.find("<Attribute uuid=").unwrap();
        let end = products[start..].find("</Attribute>").unwrap() + start + "</Attribute>".len();
        let without_field = format!("{}{}", &products[..start], &products[end..]);
        let make = |source: &str| {
            let files = vec![
                (
                    base.join("Configuration.xml"),
                    Arc::new(configuration.as_bytes().to_vec()),
                ),
                (
                    base.join("Languages/Русский.xml"),
                    Arc::new(std::fs::read(base.join("Languages/Русский.xml")).unwrap()),
                ),
                (
                    base.join("Catalogs/CovBindingProducts.xml"),
                    Arc::new(source.as_bytes().to_vec()),
                ),
                (
                    base.join("Catalogs/CovBindingUnits.xml"),
                    Arc::new(std::fs::read(corpus.join("CovBindingUnits.xml")).unwrap()),
                ),
            ];
            let context = DescriptorContext::with_files(&base, "2.20", &files).unwrap();
            let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
            let packed = |bytes: &[u8]| ibcmd_module_blob::deflate_raw(bytes).unwrap();
            let mut rows = BTreeMap::from([("root".into(), packed(&root::root_row(&facts)))]);
            for entry in context.index.objects.values() {
                let xml = &files
                    .iter()
                    .find(|(path, _)| path == &entry.path)
                    .unwrap()
                    .1;
                rows.insert(
                    entry.uuid.clone(),
                    packed(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap()),
                );
            }
            rows.insert(
                "version".into(),
                packed(&root::version_row(&facts).unwrap()),
            );
            let names = rows.keys().cloned().collect::<Vec<_>>();
            rows.insert(
                "versions".into(),
                packed(&root::versions_row(&names, || {
                    uuid::Uuid::new_v4().to_string()
                })),
            );
            rows
        };
        let before = make(&products);
        let after = make(&without_field);
        let rows = |source: &BTreeMap<String, Vec<u8>>| {
            source
                .iter()
                .map(|(name, bytes)| packed_row(name, bytes.clone()))
                .collect::<Vec<_>>()
        };
        let mut staged = rows(&after);
        let deletion =
            ibcmd_module_blob::deleted_row_with_metadata(&[], &BTreeSet::from([FIELD.into()]))
                .unwrap();
        staged.push(packed_row("deleted", deletion));
        let effective = file_infobase_effective_selected(rows(&before), staged.clone()).unwrap();
        let preimage = effective.retained_attribute_preimage.unwrap();
        assert_eq!(
            removed_retained_direct_attribute_ids(&preimage, &effective.published).unwrap(),
            BTreeSet::from([FIELD.into()])
        );
        assert!(
            removed_retained_direct_attribute_ids(&preimage, &before)
                .unwrap()
                .is_empty()
        );
        assert!(file_infobase_effective(rows(&before), staged).is_err());
        assert!(file_infobase_effective_selected(rows(&before), rows(&after)).is_err());
        let effective_add = file_infobase_effective_selected(rows(&after), rows(&before)).unwrap();
        assert!(
            removed_retained_direct_attribute_ids(
                &effective_add.retained_attribute_preimage.unwrap(),
                &after
            )
            .unwrap()
            .is_empty()
        );
    }
}
