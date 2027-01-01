//! `infobase config save` (Untru/ibcmd-rs#352): the configuration a storage
//! table publishes, written as a `.cf` straight from its rows -- no XML in
//! between. The drop-in command line (`crate::dropin`, through
//! `crate::infobase::save_config`) and the research command
//! `mssql-save-config` (SQL Server or `--rows-dir`) both run [`save_config`].
//!
//! What the container holds, and the evidence for each rule:
//!
//! - **One element per row, its stored bytes as they are.** A `Config` row's
//!   `BinaryData` is the raw-deflate stream a `.cf` element holds: the
//!   platform keeps a form body byte for byte through `config load`,
//!   `config apply` and `config save --db`
//!   (`tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/manifest.json`,
//!   `reattested`), and the base-free stage's rows become a container's
//!   entries the same way (`crate::mssql::base_free_cf`, #351).
//! - **A row stored in parts is one element.** `Config` keeps a row over
//!   10 000 000 bytes as `PartNo` 0, 1, ... (`docs/import/patch-mode.md`,
//!   section 7); the element is the parts concatenated, `DataSize` long, as
//!   the export assembles them (`fetch::assemble_binary_config_rows`).
//! - **The published rows, not the stored ones.** The same view the export
//!   reads (`install_storage_overlay`): an active online generation's alias
//!   rows under their plain names, and -- without `--db` -- a completed
//!   import's stage in `ConfigSave` in place of the rows it replaces. The
//!   generation marker `DynamicallyUpdated` says how the table holds the
//!   generations, not what the configuration is, and is left out.
//! - **`deleted` only when the published rows have it.** The platform's
//!   `config save` of an infobase whose import was not applied yet wrote one
//!   (4 unpacked bytes, an empty removal list: the stage's own row,
//!   `config_dump_info::OPTIONAL_SERVICE_NAME`), while none of the 34
//!   platform `.cf` files of `tests/fixtures/native-evidence` (saved from
//!   applied infobases, `config save --db` where the steps are recorded) and
//!   none of the 80 `.cf`/`.cfe` files of `tests/fixtures/external` carries
//!   it. In `Config` itself the row marks an unfinished operation
//!   (`mssql_config_apply::sqlgen::UNFINISHED_NAMES`); such a table, like one
//!   holding `commit` or a `*.new` row, is refused: it needs `config repair`
//!   first.
//! - **Elements in byte order of their names**, as every platform-written
//!   container of the fixtures lists them (102 of 102).
//! - **The container is the base-free bootstrap's Format15**
//!   (`ibcmd_cf::bootstrap`): 8.3.27.2214 loads it (`/LoadCfg`, commit
//!   859d171) and refuses that writer's Format16. The platform itself writes
//!   Format16 behind a Format15 preamble for a configuration in a recent
//!   compatibility mode; that preamble is not reproduced.
//! - **The third word of the file header is the element count.** Every one of
//!   the 102 platform-written containers in the fixtures has it so (a
//!   12-element `.cf` says 12, the 5-entry Format16 preamble says 5); the
//!   bootstrap's default 5 appears only in containers built without the
//!   platform (zero header times).
//! - **Element headers carry no time** (zeros), as the bootstrap writes them;
//!   the platform stamps the moment of the save into every header.
//!
//! The byte-level differences from a platform-saved file that remain are
//! listed in `docs/evidence/cf-config-save.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_cf::bootstrap::{
    BootstrapCfProfile, BootstrapPublicationCustody,
    publish_bootstrap_patch_new_guarded_with_policy, publish_bootstrap_patch_new_with_policy,
};
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::limits::ResourceLimits;
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_core::storage::{
    MultipartIdentity, StorageBuildError, StorageKey, StoragePatch, StoragePatchEntry,
    StoragePatchOutcome, StoragePatchTarget, StorageProvenance,
};
use ibcmd_v8::format::Revision;
use serde::Serialize;

use super::args::MssqlSaveConfigArgs;
use ibcmd_platform_spec::adapters::mssql_legacy::MssqlConfigurationTableRole;

use super::{
    DYNAMIC_UPDATE_MARKER_ROW, STAGE_NEW_SUFFIX, build_dump_file_name_batches, dynamic_generation,
    fetch_binary_rows, fetch_row_headers, install_storage_overlay, offline_rows, sql_password,
};

/// The storage profile the saved container's entries are recorded under.
const STORAGE_PROFILE: &str = "storage:mssql-config-rows";

/// Which configuration a save writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SavedConfiguration {
    /// `config save`: the main configuration -- a completed import's stage in
    /// `ConfigSave` over `Config`, or `Config` when nothing is staged.
    Main,
    /// `config save --db`: the database configuration, `Config` alone.
    Database,
}

/// One save: where the rows come from and where the `.cf` goes.
pub struct ConfigSaveRequest<'a> {
    /// The server; a detached one when `rows_dir` answers every read.
    pub sql: &'a crate::sql::SqlExec,
    pub database: &'a str,
    /// A folder of `<FileName>__part<N>.bin` files read as the `Config`
    /// table instead of a server (`offline_rows`).
    pub rows_dir: Option<&'a Path>,
    /// A file infobase (the directory holding 1Cv8.1CD) read instead of a
    /// server (`--db-path`, #352).
    pub file_infobase: Option<&'a Path>,
    /// PostgreSQL rows read through the existing repeatable-read snapshot.
    pub postgres: Option<&'a crate::sql::postgres::PgTarget>,
    pub configuration: SavedConfiguration,
    pub output: &'a Path,
    /// Replace an existing file (the drop-in) instead of refusing it.
    pub overwrite: bool,
}

/// What a save wrote.
#[derive(Debug, Clone, Serialize)]
pub struct ConfigSaveReport {
    pub output: PathBuf,
    pub configuration: SavedConfiguration,
    /// `Config`, `Config+ConfigSave` (a completed stage published over it) or
    /// `rows-dir`.
    pub source: &'static str,
    /// Elements written: one per published row.
    pub elements: usize,
    /// Of them, rows read from the stage in `ConfigSave`.
    pub staged_elements: usize,
    /// Of them, rows an online generation keeps under an alias.
    pub generation_aliases: usize,
    /// Of them, rows the table stores in more than one part.
    pub multi_part_rows: usize,
    /// Published rows that are not configuration and were left out.
    pub left_out: Vec<String>,
    /// The elements' bytes, as stored.
    pub packed_bytes: u64,
    pub revision: &'static str,
    /// The file header's third word: the element count.
    pub storage_word: u32,
    pub bytes_written: u64,
}

/// The rows of a configuration, as a `.cf` holds them.
#[derive(Debug, Default)]
pub(crate) struct PublishedRows {
    /// File name -> stored bytes (parts concatenated), in byte order.
    pub rows: BTreeMap<String, Vec<u8>>,
    pub staged: usize,
    pub generation_aliases: usize,
    pub multi_part: usize,
    pub left_out: Vec<String>,
}

/// `mssql-save-config`: the research command over [`save_config`].
pub fn save_config_command(args: &MssqlSaveConfigArgs) -> Result<ConfigSaveReport> {
    let configuration = if args.db {
        SavedConfiguration::Database
    } else {
        SavedConfiguration::Main
    };
    let sql = match &args.rows_dir {
        Some(_) => crate::sql::SqlExec::detached("--rows-dir reads every row from its folder"),
        None => {
            if args.database.trim().is_empty() {
                bail!("--database is required unless --rows-dir is given");
            }
            let password = sql_password(
                args.sql_user.as_deref(),
                args.sql_pwd.as_deref(),
                &args.sql_pwd_env,
            );
            crate::sql::SqlExec::from_options(crate::sql::SqlOptions {
                sqlcmd: args.sqlcmd.as_deref(),
                bcp: args.bcp_executable.as_deref(),
                server: &args.server,
                user: args.sql_user.as_deref(),
                password: password.as_deref(),
                password_env: &args.sql_pwd_env,
                trust_server_certificate: args.trust_server_certificate,
            })?
        }
    };
    save_config(&ConfigSaveRequest {
        sql: &sql,
        database: &args.database,
        rows_dir: args.rows_dir.as_deref(),
        file_infobase: None,
        postgres: None,
        configuration,
        output: &args.output,
        overwrite: args.overwrite,
    })
}

/// Reads the rows the request names and writes them as a `.cf`.
pub fn save_config(request: &ConfigSaveRequest<'_>) -> Result<ConfigSaveReport> {
    save_config_with_policy(request, SourceOperationPolicy::Bounded, &mut || Ok(()))
}

/// Normal infobase saves use the owned Source policy; research callers keep
/// the bounded compatibility entry point. Both keep identical selection and
/// unfinished-operation semantics.
pub fn save_config_with_policy(
    request: &ConfigSaveRequest<'_>,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<ConfigSaveReport> {
    check()?;
    if request.postgres.is_some() && (request.rows_dir.is_some() || request.file_infobase.is_some())
    {
        bail!("PostgreSQL save cannot also select rows-dir or a file infobase");
    }
    if request.rows_dir.is_none()
        && let Some(source) = request.file_infobase
    {
        refuse_source_output(source, request.output)?;
    }
    // The view this save resolves ends with it (#409 F-2), as an export's.
    let _views = dynamic_generation::StorageViewScope::begin(request.database);
    let (_offline, stored_names) = activate_config_source(
        request.rows_dir,
        request.file_infobase,
        request.postgres,
        request.configuration,
        false,
    )?;
    check()?;
    let published = published_rows(
        request.sql,
        request.database,
        request.configuration == SavedConfiguration::Main,
        stored_names.as_ref(),
        check,
    )?;
    let source = if request.postgres.is_some() {
        "postgres-infobase"
    } else if request.rows_dir.is_some() {
        "rows-dir"
    } else if request.file_infobase.is_some() {
        "file-infobase"
    } else if published.staged > 0 {
        "Config+ConfigSave"
    } else {
        "Config"
    };
    let PublishedRows {
        rows,
        staged,
        generation_aliases,
        multi_part,
        left_out,
    } = published;
    let written =
        write_rows_cf_with_policy(rows, request.output, request.overwrite, policy, check)?;
    Ok(ConfigSaveReport {
        output: request.output.to_path_buf(),
        configuration: request.configuration,
        source,
        elements: written.elements,
        staged_elements: staged,
        generation_aliases,
        multi_part_rows: multi_part,
        left_out,
        packed_bytes: written.packed_bytes,
        revision: "format15",
        storage_word: written.storage_word,
        bytes_written: written.bytes_written,
    })
}

fn activate_config_source(
    rows_dir: Option<&Path>,
    file_infobase: Option<&Path>,
    postgres: Option<&crate::sql::postgres::PgTarget>,
    configuration: SavedConfiguration,
    checked_generation: bool,
) -> Result<(
    Option<offline_rows::OfflineRowsGuard>,
    Option<BTreeSet<String>>,
)> {
    if let Some(target) = postgres {
        let (rows, names) = super::postgres_infobase::load_with_stored_names(
            target,
            configuration == SavedConfiguration::Database,
        )?;
        return Ok((Some(offline_rows::activate_rows(rows)?), Some(names)));
    }
    Ok(match (rows_dir, file_infobase) {
        (Some(dir), _) => (Some(offline_rows::activate(dir)?), None),
        (None, Some(path)) => {
            // Preserve original CONFIG names for the unfinished-operation
            // gate, separately from the selected effective stage.
            let (rows, names) = match configuration {
                SavedConfiguration::Main => {
                    let (rows, names) = if checked_generation {
                        super::file_infobase::load_generation_with_stored_names(path)?
                    } else {
                        super::file_infobase::load_with_stored_names(path)?
                    };
                    (rows, Some(names))
                }
                SavedConfiguration::Database => (super::file_infobase::load_stored(path)?, None),
            };
            (Some(offline_rows::activate_rows(rows)?), names)
        }
        (None, None) => (None, None),
    })
}

/// Read just the effective main generation identity from the shared File/PG
/// snapshot. No XML or CF output is created. MSSQL callers must use the
/// dedicated held reader and supply its independent lock receipts.
pub fn read_generation_id(
    sql: &crate::sql::SqlExec,
    database: &str,
    file_infobase: Option<&Path>,
    postgres: Option<&crate::sql::postgres::PgTarget>,
) -> Result<String> {
    anyhow::ensure!(
        file_infobase.is_some() || postgres.is_some(),
        "MSSQL generation identity requires held physical table counts"
    );
    read_generation_id_inner(sql, database, file_infobase, postgres, None)
}

/// Independent COUNT_BIG receipts from the dedicated session's two base
/// table locks; carried into the same session's physical row census.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MssqlGenerationCounts {
    pub config: u64,
    pub configsave: u64,
}

/// The caller holds both base table locks on one dedicated MSSQL session
/// until the complete read has been confirmed and the transaction rolled back.
pub fn read_mssql_generation_id(
    sql: &crate::sql::SqlExec,
    database: &str,
    counts: MssqlGenerationCounts,
) -> Result<String> {
    read_generation_id_inner(sql, database, None, None, Some(counts))
}

/// Declarative common attribute names from the already checked File or PG
/// reader. The caller owns the engine guard throughout offline activation.
pub fn read_separator_list(
    sql: &crate::sql::SqlExec,
    database: &str,
    file: Option<&Path>,
    postgres: Option<&crate::sql::postgres::PgTarget>,
) -> Result<Vec<String>> {
    anyhow::ensure!(
        offline_rows::active().is_none() && !super::fetch::row_overrides_configured(),
        "separator inventory cannot use research or another operation's rows"
    );
    let _views = dynamic_generation::StorageViewScope::begin(database);
    let (rows, names) = match (file, postgres) {
        (Some(path), None) => super::file_infobase::load_settled_main(path)?,
        (None, Some(target)) => super::postgres_infobase::load_settled_main(target)?,
        _ => bail!("separator inventory requires exactly one local File or PostgreSQL target"),
    };
    let _offline = offline_rows::activate_rows(rows)?;
    let table = MssqlConfigurationTableRole::Current.sql_name();
    let sizes =
        checked_generation_headers(&fetch_row_headers(sql, database, table, &BTreeSet::new())?)?;
    anyhow::ensure!(
        sizes.keys().eq(names.iter()),
        "settled metadata census differs from held rows"
    );
    settled_separator_names(sql, database, table, &sizes)
}

/// Same held MSSQL physical count receipts as generation-id; never use the
/// unprotected pooled reader or a staged effective generation.
pub fn read_mssql_separator_list(
    sql: &crate::sql::SqlExec,
    database: &str,
    counts: MssqlGenerationCounts,
) -> Result<Vec<String>> {
    anyhow::ensure!(
        offline_rows::active().is_none() && !super::fetch::row_overrides_configured(),
        "separator inventory cannot use research or another operation's rows"
    );
    anyhow::ensure!(
        counts.configsave == 0,
        "prepared main configuration is not admitted for separator inventory"
    );
    let _views = dynamic_generation::StorageViewScope::begin(database);
    let census = checked_mssql_generation_census(sql, database, counts)?;
    let sizes = checked_generation_headers(&census.config)?;
    settled_separator_names(
        sql,
        database,
        MssqlConfigurationTableRole::Current.sql_name(),
        &sizes,
    )
}

fn settled_separator_names(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    sizes: &BTreeMap<String, i64>,
) -> Result<Vec<String>> {
    let names = sizes.keys().cloned().collect::<BTreeSet<_>>();
    anyhow::ensure!(
        names.iter().all(|name| {
            !name.eq_ignore_ascii_case(DYNAMIC_UPDATE_MARKER_ROW)
                && !dynamic_generation::is_dynamic_generation_alias(&name.to_ascii_lowercase())
                && !name.to_ascii_lowercase().ends_with(STAGE_NEW_SUFFIX)
                && !ibcmd_config_apply::mssql_config_apply::sqlgen::UNFINISHED_NAMES
                    .iter()
                    .any(|unfinished| name.eq_ignore_ascii_case(unfinished))
        }),
        "unclassified dynamic or unfinished configuration inventory"
    );
    super::data_separation::collect_names(&names, |selected| {
        generation_rows(sql, database, table, sizes, selected)
    })
}

fn read_generation_id_inner(
    sql: &crate::sql::SqlExec,
    database: &str,
    file_infobase: Option<&Path>,
    postgres: Option<&crate::sql::postgres::PgTarget>,
    counts: Option<MssqlGenerationCounts>,
) -> Result<String> {
    use ibcmd_restructure::configuration_service::{
        inflate_complete_row, parse_root_plain, parse_version_plain,
    };
    use ibcmd_restructure::service_cache::configuration_rows as service;
    anyhow::ensure!(
        offline_rows::active().is_none() && !super::fetch::row_overrides_configured(),
        "generation identity cannot use a research row override or an already active offline source"
    );
    let own_reader = matches!(sql.backend(), crate::sql::SqlBackend::Client(_));
    anyhow::ensure!(own_reader, "generation identity requires an own row reader");
    anyhow::ensure!(
        file_infobase.is_none() || postgres.is_none(),
        "generation identity has multiple source backends"
    );
    crate::cancel::check()?;
    let _views = dynamic_generation::StorageViewScope::begin(database);
    let (_offline, stored_names) = activate_config_source(
        None,
        file_infobase,
        postgres,
        SavedConfiguration::Main,
        true,
    )?;
    let table = MssqlConfigurationTableRole::Current.sql_name();
    let tree = offline_rows::active().and_then(|rows| rows.object_generation.clone());
    let census = counts
        .map(|counts| checked_mssql_generation_census(sql, database, counts))
        .transpose()?;
    let (headers, stored_empty) =
        effective_headers(sql, database, table, true, stored_names.as_ref(), census)?;
    if headers.is_empty() {
        anyhow::ensure!(
            stored_empty,
            "nonempty stored configuration has no effective inventory"
        );
        return Ok(
            tree.unwrap_or_else(|| super::config_dump_info::config_version(uuid::Uuid::nil()))
        );
    }
    let sizes = checked_generation_headers(&headers)?;
    let inventory = sizes.keys().cloned().collect::<BTreeSet<_>>();
    let required = [service::ROOT, service::VERSION, service::VERSIONS]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let mut rows = generation_rows(sql, database, table, &sizes, &required)?;
    let versions = rows
        .remove(service::VERSIONS)
        .context("missing effective versions row")?;
    let generation = super::config_dump_info::read_effective_generation(&versions, &inventory)?;
    let root = parse_root_plain(&inflate_complete_row(
        &rows
            .remove(service::ROOT)
            .context("missing effective root row")?,
    )?)?;
    anyhow::ensure!(
        root.configuration_uuid != ibcmd_restructure::brace::NIL_UUID,
        "effective configuration root identity is nil"
    );
    let version = parse_version_plain(&inflate_complete_row(
        &rows
            .remove(service::VERSION)
            .context("missing effective version row")?,
    )?)?;
    let descriptor = generation_rows(
        sql,
        database,
        table,
        &sizes,
        &BTreeSet::from([root.configuration_uuid.clone()]),
    )?;
    let descriptor = descriptor
        .get(&root.configuration_uuid)
        .context("missing effective configuration descriptor")?;
    // Prove the required owner payload is complete but do not export or
    // decode its metadata families merely to read the identity.
    let descriptor =
        inflate_complete_row(descriptor).context("incomplete configuration descriptor")?;
    let facts = ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts(
        &ibcmd_restructure::brace::parse_row_strict(&descriptor)?,
    )?;
    anyhow::ensure!(
        facts.uuid == root.configuration_uuid && facts.compatibility == version.compatibility,
        "effective root descriptor identity or compatibility differs"
    );
    crate::cancel::check()?;
    Ok(tree.unwrap_or_else(|| super::config_dump_info::config_version(generation)))
}

struct PhysicalGenerationCensus {
    config: Vec<super::ConfigRowHeader>,
    configsave: Vec<super::ConfigRowHeader>,
}

fn checked_mssql_generation_census(
    sql: &crate::sql::SqlExec,
    database: &str,
    counts: MssqlGenerationCounts,
) -> Result<PhysicalGenerationCensus> {
    let checked = |role: MssqlConfigurationTableRole, count| -> Result<_> {
        let table = role.sql_name();
        let (headers, actual) = super::fetch::generation_raw_headers(sql, database, table, count)?;
        let declared = checked_generation_headers(&headers)?;
        for (name, size) in &declared {
            anyhow::ensure!(
                actual.get(name) == Some(size),
                "{table}: DataSize differs from physical byte length for {name}"
            );
        }
        Ok(headers)
    };
    Ok(PhysicalGenerationCensus {
        config: checked(MssqlConfigurationTableRole::Current, counts.config)?,
        configsave: checked(MssqlConfigurationTableRole::Saved, counts.configsave)?,
    })
}

/// Read each physical part in the caller's held, ordinary MSSQL transaction.
/// Unlike the export path, this does not project or override any row names.
pub(super) fn read_mssql_main_tables_for_check(
    sql: &crate::sql::SqlExec,
    database: &str,
    counts: MssqlGenerationCounts,
) -> Result<super::config_check::MainTables> {
    let census = checked_mssql_generation_census(sql, database, counts)?;
    let client = sql
        .client()
        .context("metadata check requires an own MSSQL client")?;
    let read = |role: MssqlConfigurationTableRole, headers: Vec<super::ConfigRowHeader>| {
        let sizes = checked_generation_headers(&headers)?;
        let mut expected = headers
            .into_iter()
            .map(|header| ((header.file_name, header.part_no), header.data_size))
            .collect::<BTreeMap<_, _>>();
        let table = role.sql_name();
        let statement = format!(
            "SELECT FileName, PartNo, DataSize, BinaryData FROM {}.dbo.{} ORDER BY FileName, PartNo OPTION (EXPAND VIEWS)",
            super::quote_ident(database),
            super::quote_ident(table),
        );
        let mut parts = Vec::new();
        client.read_rows(&statement, &[], &mut |mut row| {
            crate::cancel::check()?;
            anyhow::ensure!(row.values.len() == 4, "incomplete metadata payload columns");
            let part_no = i32::try_from(row.i64(1)?)?;
            let data_size = row.i64(2)?;
            let file_name = row.take_text(0)?;
            anyhow::ensure!(
                expected.remove(&(file_name.clone(), part_no)) == Some(data_size),
                "metadata payload part differs from physical census"
            );
            parts.try_reserve(1)?;
            parts.push(super::BinaryConfigRow {
                file_name,
                part_no,
                data_size,
                binary: row.take_binary(3)?,
            });
            Ok(())
        })?;
        anyhow::ensure!(expected.is_empty(), "metadata payload part missing");
        let rows = super::fetch::assemble_binary_config_rows(parts)?
            .into_iter()
            .map(|row| {
                anyhow::ensure!(
                    sizes.get(&row.file_name) == Some(&row.data_size),
                    "metadata payload length mismatch"
                );
                Ok((row.file_name, row.binary))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        anyhow::ensure!(
            rows.len() == sizes.len(),
            "metadata payload inventory differs"
        );
        Ok(rows)
    };
    Ok((
        read(MssqlConfigurationTableRole::Current, census.config)?,
        read(MssqlConfigurationTableRole::Saved, census.configsave)?,
    ))
}

/// Check every effective physical header rather than treating a set of
/// logical names as evidence of a complete multipart row.
fn checked_generation_headers(headers: &[super::ConfigRowHeader]) -> Result<BTreeMap<String, i64>> {
    let mut groups = BTreeMap::<String, (i64, BTreeSet<i32>)>::new();
    let mut folded = BTreeMap::<String, String>::new();
    for header in headers {
        crate::cancel::check()?;
        anyhow::ensure!(
            !header.file_name.is_empty()
                && !header.file_name.contains('\0')
                && header.data_size >= 0
                && header.part_no >= 0,
            "invalid effective row header"
        );
        let folded_name = header.file_name.to_lowercase();
        if let Some(name) = folded.insert(folded_name, header.file_name.clone()) {
            anyhow::ensure!(name == header.file_name, "aliased effective row names");
        }
        let (size, parts) = groups
            .entry(header.file_name.clone())
            .or_insert_with(|| (header.data_size, BTreeSet::new()));
        anyhow::ensure!(
            *size == header.data_size && parts.insert(header.part_no),
            "inconsistent effective row {} parts",
            header.file_name
        );
    }
    groups
        .into_iter()
        .map(|(name, (size, parts))| {
            anyhow::ensure!(
                parts
                    .into_iter()
                    .enumerate()
                    .all(|(index, part)| i32::try_from(index).ok() == Some(part)),
                "effective row {name} has a part gap"
            );
            Ok((name, size))
        })
        .collect()
}

fn generation_rows(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    sizes: &BTreeMap<String, i64>,
    names: &BTreeSet<String>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    for name in names {
        anyhow::ensure!(
            sizes.contains_key(name),
            "required effective row {name} is missing"
        );
    }
    let mut result = BTreeMap::new();
    // Exact selection: no multi-connection slicing or large range read
    // between a root descriptor UUID and the service names.
    for row in fetch_binary_rows(sql, database, table, names, false)? {
        crate::cancel::check()?;
        anyhow::ensure!(
            names.contains(&row.file_name)
                && sizes.get(&row.file_name) == Some(&row.data_size)
                && row.part_no == 0
                && i64::try_from(row.binary.len())? == row.data_size,
            "required effective row header and payload differ"
        );
        anyhow::ensure!(
            result.insert(row.file_name, row.binary).is_none(),
            "duplicate required effective row"
        );
    }
    anyhow::ensure!(
        result.len() == names.len(),
        "required effective row payload missing"
    );
    Ok(result)
}

#[cfg(test)]
mod generation_tests {
    use super::*;
    use crate::sql::{
        Dbms, ScriptVariables, SqlClient, SqlExec, SqlLogin, SqlParam, SqlRow, SqlTarget, SqlValue,
    };
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use ibcmd_restructure::names::deflate;
    use std::sync::{Arc, Mutex};

    fn rows(profile: &str, generation: uuid::Uuid) -> BTreeMap<String, Vec<u8>> {
        let fixture = if profile == "2.20" {
            "empty-xml-8.3.27"
        } else {
            "empty-xml-8.5.1"
        };
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase")
            .join(fixture);
        let configuration = Arc::new(std::fs::read(source.join("Configuration.xml")).unwrap());
        let language = source.join("Languages/Русский.xml");
        let files = vec![
            (source.join("Configuration.xml"), Arc::clone(&configuration)),
            (language.clone(), Arc::new(std::fs::read(language).unwrap())),
        ];
        let context = DescriptorContext::with_files(&source, profile, &files).unwrap();
        let facts = root::configuration_facts(&configuration).unwrap();
        let mut rows = BTreeMap::from([
            ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
            (
                "version".into(),
                deflate(&root::version_row(&facts).unwrap()).unwrap(),
            ),
        ]);
        let mut objects = BTreeSet::new();
        for entry in context.index.objects.values() {
            let bytes = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
            let plain = compile_descriptor(&entry.kind, &entry.path, bytes, &context).unwrap();
            objects.insert(entry.uuid.clone());
            rows.insert(entry.uuid.clone(), deflate(&plain).unwrap());
        }
        // Measured native uncounted tail: the generation plus every object
        // pair is present, but the declared count excludes the final pair.
        let mut version = format!("\u{feff}{{1,{},\"\",{}", objects.len(), generation);
        for (index, name) in objects.into_iter().enumerate() {
            version.push_str(&format!(
                ",\"{name}\",{}",
                uuid::Uuid::from_u128((index + 10) as u128)
            ));
        }
        version.push('}');
        rows.insert("versions".into(), deflate(version.as_bytes()).unwrap());
        rows
    }

    struct SqlFixture {
        active: BTreeMap<String, Vec<u8>>,
        staged: BTreeMap<String, Vec<u8>>,
        calls: Arc<Mutex<Vec<String>>>,
        fault: PhysicalFault,
    }

    #[derive(Default)]
    enum PhysicalFault {
        #[default]
        None,
        Truncated {
            staged: bool,
            name: String,
        },
        Omitted {
            staged: bool,
            name: String,
        },
        NullOctets {
            staged: bool,
            name: String,
        },
        Split {
            staged: bool,
            name: String,
        },
        OmitMarkerPayload,
    }

    impl SqlClient for SqlFixture {
        fn dbms(&self) -> Dbms {
            Dbms::SqlServer
        }
        fn max_connections(&self) -> usize {
            1
        }
        fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
            bail!("fixture cannot write")
        }
        fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
            bail!("fixture cannot write")
        }
        fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
            bail!("fixture cannot write")
        }
        fn query_json(&self, _: &str) -> Result<Option<String>> {
            bail!("unexpected fixture query")
        }
        fn read_rows(
            &self,
            sql: &str,
            _: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            let index = {
                let mut calls = self.calls.lock().unwrap();
                let index = calls.len();
                calls.push(sql.to_owned());
                index
            };
            let complete = self.staged.contains_key("versions")
                && !self.staged.contains_key("commit")
                && !self.staged.keys().any(|name| name.ends_with(".new"));
            let mut effective = self.active.clone();
            if complete {
                effective.extend(self.staged.clone());
            }
            let raw_payload = sql.starts_with("SELECT FileName, PartNo, DataSize, BinaryData FROM")
                && sql.contains("OPTION (EXPAND VIEWS)");
            let (selected, payload) = match index {
                0 => {
                    assert!(
                        sql.contains("Config]")
                            && sql.contains("DATALENGTH(BinaryData)")
                            && sql.contains("OPTION (EXPAND VIEWS)")
                    );
                    (&self.active, false)
                }
                1 => {
                    assert!(
                        sql.contains("ConfigSave")
                            && sql.contains("DATALENGTH(BinaryData)")
                            && sql.contains("OPTION (EXPAND VIEWS)")
                    );
                    (&self.staged, false)
                }
                2 | 3 if raw_payload => {
                    assert!(sql.contains(if index == 2 {
                        ".dbo.[Config]"
                    } else {
                        ".dbo.[ConfigSave]"
                    }));
                    (
                        if index == 2 {
                            &self.active
                        } else {
                            &self.staged
                        },
                        true,
                    )
                }
                2 if complete => {
                    assert!(sql.contains("ConfigSave") && sql.contains("N'versions'"));
                    (&self.staged, true)
                }
                _ => {
                    assert!(sql.contains("BinaryData"));
                    (&effective, true)
                }
            };
            for (name, bytes) in selected {
                if payload && !raw_payload && !sql.contains(&format!("N'{name}'")) {
                    continue;
                }
                if payload
                    && matches!(&self.fault, PhysicalFault::OmitMarkerPayload)
                    && name == "DynamicallyUpdated"
                {
                    continue;
                }
                let raw_staged = index == 1;
                if !payload
                    && matches!(&self.fault, PhysicalFault::Omitted { staged, name: missing } if *staged == raw_staged && missing == name)
                {
                    continue;
                }
                let declared = if !payload
                    && matches!(&self.fault, PhysicalFault::Truncated { staged, name: damaged } if *staged == raw_staged && damaged == name)
                {
                    bytes.len() + 1
                } else {
                    bytes.len()
                };
                if !payload
                    && matches!(&self.fault, PhysicalFault::Split { staged, name: split } if *staged == raw_staged && split == name)
                {
                    assert!(bytes.len() > 1);
                    for (part, bytes_in_part) in [bytes.len() / 2, bytes.len() - bytes.len() / 2]
                        .into_iter()
                        .enumerate()
                    {
                        each(SqlRow {
                            result_set: 0,
                            values: vec![
                                SqlValue::Text(name.clone()),
                                SqlValue::Int(part as i64),
                                SqlValue::Int(declared as i64),
                                SqlValue::Int(bytes_in_part as i64),
                            ],
                        })?;
                    }
                    continue;
                }
                let mut values = vec![
                    SqlValue::Text(name.clone()),
                    SqlValue::Int(0),
                    SqlValue::Int(declared as i64),
                ];
                if payload {
                    values.push(SqlValue::Binary(bytes.clone()));
                } else if matches!(&self.fault, PhysicalFault::NullOctets { staged, name: damaged } if *staged == raw_staged && damaged == name)
                {
                    values.push(SqlValue::Null);
                } else {
                    values.push(SqlValue::Int(bytes.len() as i64));
                }
                each(SqlRow {
                    result_set: 0,
                    values,
                })?;
            }
            Ok(())
        }
    }

    fn sql_fixture(
        active: BTreeMap<String, Vec<u8>>,
        staged: BTreeMap<String, Vec<u8>>,
    ) -> (Result<String>, Vec<String>) {
        sql_fixture_with_fault(active, staged, PhysicalFault::None)
    }

    fn sql_fixture_with_fault(
        active: BTreeMap<String, Vec<u8>>,
        staged: BTreeMap<String, Vec<u8>>,
        fault: PhysicalFault,
    ) -> (Result<String>, Vec<String>) {
        sql_fixture_read(active, staged, fault, read_mssql_generation_id)
    }

    fn sql_fixture_read<T>(
        active: BTreeMap<String, Vec<u8>>,
        staged: BTreeMap<String, Vec<u8>>,
        fault: PhysicalFault,
        read: impl FnOnce(&SqlExec, &str, MssqlGenerationCounts) -> Result<T>,
    ) -> (Result<T>, Vec<String>) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let counts = MssqlGenerationCounts {
            config: active.len() as u64
                + u64::from(matches!(&fault, PhysicalFault::Split { staged: false, .. })),
            configsave: staged.len() as u64
                + u64::from(matches!(&fault, PhysicalFault::Split { staged: true, .. })),
        };
        let sql = SqlExec::with_client(
            SqlTarget {
                server: "synthetic".into(),
                database: None,
                login: SqlLogin::Integrated,
                trust_server_certificate: false,
            },
            Box::new(SqlFixture {
                active,
                staged,
                calls: Arc::clone(&calls),
                fault,
            }),
        );
        let result = read(&sql, "synthetic", counts);
        let calls = calls.lock().unwrap().clone();
        (result, calls)
    }

    #[test]
    fn data_separation_mssql_uses_held_metadata_only_and_refuses_nonempty_stage() {
        let _engine = ibcmd_cancel::engine();
        for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
            let active = super::super::data_separation::tests::fixture(profile, dialect);
            let (result, calls) = sql_fixture_read(
                active.clone(),
                BTreeMap::new(),
                PhysicalFault::None,
                read_mssql_separator_list,
            );
            assert_eq!(result.unwrap(), ["ZРазделитель", "ASeparator"]);
            assert!(calls.iter().all(
                |query| query.contains(".dbo.[Config]") || query.contains(".dbo.[ConfigSave]")
            ));
            let mut unclassified = active.clone();
            unclassified.insert("asset_DYNUPDATE_unclassified".into(), vec![1]);
            let (refused, calls) = sql_fixture_read(
                unclassified,
                BTreeMap::new(),
                PhysicalFault::None,
                read_mssql_separator_list,
            );
            assert!(
                refused
                    .unwrap_err()
                    .to_string()
                    .contains("unclassified dynamic")
            );
            assert_eq!(calls.len(), 2, "only the raw census may be read on refusal");
            let (refused, calls) = sql_fixture_read(
                active.clone(),
                active,
                PhysicalFault::None,
                read_mssql_separator_list,
            );
            assert!(refused.is_err());
            assert!(calls.is_empty());
        }
    }

    #[test]
    fn generation_id_mssql_uses_effective_native_inventory_for_both_profiles() {
        let _engine = ibcmd_cancel::engine();
        let initial = uuid::Uuid::from_u128(1);
        let later = uuid::Uuid::from_u128(2);
        for profile in ["2.20", "2.21"] {
            let active = rows(profile, initial);
            let staged = rows(profile, later);
            let (empty, calls) = sql_fixture(BTreeMap::new(), BTreeMap::new());
            assert_eq!(empty.unwrap(), "0".repeat(40));
            assert_eq!(calls.len(), 2);
            let (stored, calls) = sql_fixture(active.clone(), BTreeMap::new());
            assert_eq!(
                stored.unwrap(),
                super::super::config_dump_info::config_version(initial)
            );
            assert_eq!(calls.len(), 4);
            let (selected, calls) = sql_fixture(active.clone(), staged.clone());
            assert_eq!(
                selected.unwrap(),
                super::super::config_dump_info::config_version(later)
            );
            assert_eq!(calls.len(), 5);
            let (first_stage, _) = sql_fixture(BTreeMap::new(), staged.clone());
            assert_eq!(
                first_stage.unwrap(),
                super::super::config_dump_info::config_version(later)
            );
            let incomplete = BTreeMap::from([("root".into(), staged["root"].clone())]);
            assert_eq!(
                sql_fixture(active.clone(), incomplete).0.unwrap(),
                super::super::config_dump_info::config_version(initial)
            );
            let mut marked = staged.clone();
            marked.insert("commit".into(), vec![1]);
            assert_eq!(
                sql_fixture(active.clone(), marked).0.unwrap(),
                super::super::config_dump_info::config_version(initial)
            );
            let mut malformed = active.clone();
            malformed.insert("version".into(), vec![42]);
            assert!(sql_fixture(malformed, BTreeMap::new()).0.is_err());
            let mut missing = active;
            missing.remove("root");
            assert!(sql_fixture(missing, BTreeMap::new()).0.is_err());
        }
    }

    #[test]
    fn config_check_mssql_reads_both_complete_raw_tables() {
        let _engine = ibcmd_cancel::engine();
        use super::super::config_check::capture_mssql;
        for profile in ["2.20", "2.21"] {
            let active = rows(profile, uuid::Uuid::from_u128(1));
            let stage = rows(profile, uuid::Uuid::from_u128(2));
            for (stored, prepared) in [
                (BTreeMap::new(), BTreeMap::new()),
                (active.clone(), BTreeMap::new()),
                (active.clone(), stage.clone()),
                (BTreeMap::new(), stage.clone()),
            ] {
                let nonempty = !stored.is_empty() || !prepared.is_empty();
                let (result, calls) =
                    sql_fixture_read(stored, prepared, PhysicalFault::None, capture_mssql);
                let result = result.unwrap();
                if nonempty {
                    assert_eq!(result.source_version.as_str(), profile);
                }
                assert_eq!(calls.len(), 4);
                assert!(
                    calls
                        .iter()
                        .all(|sql| sql.contains("OPTION (EXPAND VIEWS)"))
                );
            }
            let mut partial = stage.clone();
            partial.remove("root");
            let (malformed, _) =
                sql_fixture_read(BTreeMap::new(), partial, PhysicalFault::None, capture_mssql);
            assert!(malformed.is_err());
            let (missing, _) = sql_fixture_read(
                active,
                stage,
                PhysicalFault::Truncated {
                    staged: true,
                    name: "root".into(),
                },
                capture_mssql,
            );
            assert!(missing.is_err());
        }
    }

    #[test]
    fn generation_id_mssql_refuses_nonrequired_truncated_parts() {
        use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};
        let _engine = ibcmd_cancel::engine();
        let active = rows("2.20", uuid::Uuid::from_u128(1));
        let stage = rows("2.20", uuid::Uuid::from_u128(2));
        let root = parse_root_plain(&inflate_complete_row(&active["root"]).unwrap()).unwrap();
        let object = active
            .keys()
            .find(|name| {
                ![
                    "root",
                    "version",
                    "versions",
                    root.configuration_uuid.as_str(),
                ]
                .contains(&name.as_str())
            })
            .unwrap()
            .clone();
        let (result, calls) = sql_fixture_with_fault(
            active.clone(),
            BTreeMap::new(),
            PhysicalFault::Truncated {
                staged: false,
                name: object.clone(),
            },
        );
        assert!(
            result.is_err(),
            "truncated final physical part of a listed non-service row certified a generation: {result:?}"
        );
        assert_eq!(calls.len(), 1);
        let (result, calls) = sql_fixture_with_fault(
            active.clone(),
            stage.clone(),
            PhysicalFault::Truncated {
                staged: true,
                name: object.clone(),
            },
        );
        assert!(
            result.is_err(),
            "truncated selected stage certified a generation: {result:?}"
        );
        assert_eq!(calls.len(), 2);
        let incomplete = BTreeMap::from([(object.clone(), stage[&object].clone())]);
        let (result, calls) = sql_fixture_with_fault(
            active.clone(),
            incomplete,
            PhysicalFault::Truncated {
                staged: true,
                name: object,
            },
        );
        assert!(
            result.is_err(),
            "physically truncated incomplete stage was accepted: {result:?}"
        );
        assert_eq!(calls.len(), 2);
    }

    #[test]
    fn generation_id_mssql_refuses_missing_census_rows() {
        let _engine = ibcmd_cancel::engine();
        let active = rows("2.20", uuid::Uuid::from_u128(1));
        let stage = rows("2.20", uuid::Uuid::from_u128(2));
        let mut extra = active.clone();
        extra.insert("extra".into(), vec![1, 2]);
        let (result, calls) = sql_fixture_with_fault(
            extra,
            BTreeMap::new(),
            PhysicalFault::Omitted {
                staged: false,
                name: "extra".into(),
            },
        );
        assert!(
            result.is_err(),
            "omitted header from protected Config census was accepted: {result:?}"
        );
        assert_eq!(calls.len(), 1);
        let mut extra = stage;
        extra.insert("extra".into(), vec![1, 2]);
        let (result, calls) = sql_fixture_with_fault(
            active,
            extra,
            PhysicalFault::Omitted {
                staged: true,
                name: "extra".into(),
            },
        );
        assert!(
            result.is_err(),
            "omitted header from protected ConfigSave census was accepted: {result:?}"
        );
        assert_eq!(calls.len(), 2);
    }

    #[test]
    fn generation_id_mssql_certifies_real_multipart_lengths_and_refuses_null_octets() {
        use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};
        let _engine = ibcmd_cancel::engine();
        let identity = uuid::Uuid::from_u128(1);
        let active = rows("2.20", identity);
        let root = parse_root_plain(&inflate_complete_row(&active["root"]).unwrap()).unwrap();
        let name = active
            .keys()
            .find(|name| {
                ![
                    "root",
                    "version",
                    "versions",
                    root.configuration_uuid.as_str(),
                ]
                .contains(&name.as_str())
            })
            .unwrap()
            .clone();
        let (good, calls) = sql_fixture_with_fault(
            active.clone(),
            BTreeMap::new(),
            PhysicalFault::Split {
                staged: false,
                name: name.clone(),
            },
        );
        assert_eq!(
            good.unwrap(),
            super::super::config_dump_info::config_version(identity)
        );
        assert_eq!(calls.len(), 4);
        let (bad, calls) = sql_fixture_with_fault(
            active,
            BTreeMap::new(),
            PhysicalFault::NullOctets {
                staged: false,
                name,
            },
        );
        assert!(format!("{:#}", bad.unwrap_err()).contains("non-null"));
        assert_eq!(calls.len(), 1);
    }

    #[test]
    fn generation_id_mssql_refuses_nil_configuration_owner_even_if_inventory_binds() {
        use ibcmd_restructure::{
            brace::{Brace, NIL_UUID, parse_row_strict, serialize_row},
            configuration_service::{inflate_complete_row, parse_root_plain},
        };
        let _engine = ibcmd_cancel::engine();
        let mut active = rows("2.20", uuid::Uuid::from_u128(1));
        let root = parse_root_plain(&inflate_complete_row(&active["root"]).unwrap()).unwrap();
        let original = active.remove(&root.configuration_uuid).unwrap();
        let mut descriptor = parse_row_strict(&inflate_complete_row(&original).unwrap()).unwrap();
        descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap()[0] = Brace::atom(NIL_UUID);
        active.insert(
            NIL_UUID.into(),
            deflate(&serialize_row(&descriptor)).unwrap(),
        );
        active.insert(
            "root".into(),
            deflate(format!("{{2,{NIL_UUID},}}").as_bytes()).unwrap(),
        );
        let versions =
            String::from_utf8(inflate_complete_row(&active["versions"]).unwrap()).unwrap();
        let versions = versions.replace(&root.configuration_uuid, NIL_UUID);
        active.insert("versions".into(), deflate(versions.as_bytes()).unwrap());
        let (result, _) = sql_fixture(active, BTreeMap::new());
        assert!(
            result.is_err(),
            "nil root identity certified nonempty configuration: {result:?}"
        );
    }

    #[test]
    fn config_check_refuses_nil_configuration_owner_even_if_descriptor_graph_binds() {
        use super::super::config_check::descriptor_graph;
        use ibcmd_restructure::{
            brace::{Brace, NIL_UUID, parse_row_strict, serialize_row},
            configuration_service::{inflate_complete_row, parse_root_plain},
        };
        let _engine = ibcmd_cancel::engine();
        for profile in ["2.20", "2.21"] {
            let mut active = rows(profile, uuid::Uuid::from_u128(1));
            let owner = parse_root_plain(&inflate_complete_row(&active["root"]).unwrap())
                .unwrap()
                .configuration_uuid;
            let (version, graph) = descriptor_graph(&active).unwrap();
            assert_eq!(version.as_str(), profile);
            assert!(graph.contains(&owner));

            // Keep the descriptor structure and its unrelated identities
            // unchanged; a matching nil key is not a valid root owner.
            let original = active.remove(&owner).unwrap();
            let mut descriptor =
                parse_row_strict(&inflate_complete_row(&original).unwrap()).unwrap();
            descriptor.as_list_mut().unwrap()[1].as_list_mut().unwrap()[0] = Brace::atom(NIL_UUID);
            active.insert(
                NIL_UUID.into(),
                deflate(&serialize_row(&descriptor)).unwrap(),
            );
            active.insert(
                "root".into(),
                deflate(format!("{{2,{NIL_UUID},}}").as_bytes()).unwrap(),
            );
            let versions =
                String::from_utf8(inflate_complete_row(&active["versions"]).unwrap()).unwrap();
            active.insert(
                "versions".into(),
                deflate(versions.replace(&owner, NIL_UUID).as_bytes()).unwrap(),
            );
            let error = descriptor_graph(&active)
                .expect_err("nil root accepted as a complete metadata graph");
            assert_eq!(
                error.to_string(),
                "effective configuration owner identity is nil"
            );
        }
    }

    #[test]
    fn generation_id_mssql_refuses_omitted_known_dynamic_history_payload() {
        let _engine = ibcmd_cancel::engine();
        let identity = uuid::Uuid::from_u128(1);
        let mut active = rows("2.20", identity);
        let history = format!("\u{feff}{{1,1,{}}}", uuid::Uuid::from_u128(42));
        active.insert("DynamicallyUpdated".into(), history.into_bytes());
        let (valid, _) = sql_fixture(active.clone(), BTreeMap::new());
        assert_eq!(
            valid.unwrap(),
            super::super::config_dump_info::config_version(identity)
        );
        let (result, calls) =
            sql_fixture_with_fault(active, BTreeMap::new(), PhysicalFault::OmitMarkerPayload);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("known dynamic generation history payload was not confirmed")
        );
        assert_eq!(calls.len(), 3);
    }

    fn message(stream: &mut std::net::TcpStream, tag: u8, body: &[u8]) {
        use std::io::Write;
        stream.write_all(&[tag]).unwrap();
        stream
            .write_all(&(4 + body.len() as u32).to_be_bytes())
            .unwrap();
        stream.write_all(body).unwrap();
    }

    fn data_row(stream: &mut std::net::TcpStream, fields: &[String]) {
        let mut body = (fields.len() as u16).to_be_bytes().to_vec();
        for field in fields {
            body.extend_from_slice(&(field.len() as u32).to_be_bytes());
            body.extend_from_slice(field.as_bytes());
        }
        message(stream, b'D', &body);
    }

    fn pg_fixture(
        active: BTreeMap<String, Vec<u8>>,
        staged: BTreeMap<String, Vec<u8>>,
    ) -> (Result<String>, Vec<String>) {
        pg_fixture_read(active, staged, read_generation_id)
    }

    fn pg_fixture_read<T>(
        active: BTreeMap<String, Vec<u8>>,
        staged: BTreeMap<String, Vec<u8>>,
        read: impl FnOnce(
            &SqlExec,
            &str,
            Option<&Path>,
            Option<&crate::sql::postgres::PgTarget>,
        ) -> Result<T>,
    ) -> (Result<T>, Vec<String>) {
        use std::io::{ErrorKind, Read};
        use std::net::TcpListener;
        use std::sync::mpsc;
        use std::time::{Duration, Instant};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let target = crate::sql::postgres::PgTarget::new(
            &listener.local_addr().unwrap().to_string(),
            "synthetic",
            None,
            None,
        )
        .unwrap();
        let (finished, client_finished) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            // A reader may legitimately refuse before opening a connection.
            // Never wait indefinitely on accept, even if that refusal is an
            // unexpected regression and the calling test will fail.
            let deadline = Instant::now() + Duration::from_secs(8);
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(connection) => break connection,
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        match client_finished.recv_timeout(Duration::from_millis(10)) {
                            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                                return Vec::new();
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                assert!(
                                    Instant::now() < deadline,
                                    "PostgreSQL fixture never received a connection"
                                );
                            }
                        }
                    }
                    Err(error) => panic!("PostgreSQL fixture accept: {error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(8)))
                .unwrap();
            let mut length = [0; 4];
            stream.read_exact(&mut length).unwrap();
            let mut startup = vec![0; u32::from_be_bytes(length) as usize - 4];
            stream.read_exact(&mut startup).unwrap();
            message(&mut stream, b'R', &[0; 4]);
            message(&mut stream, b'Z', b"I");
            let mut calls = Vec::new();
            let mut transaction_open = false;
            while let Ok(()) = stream.read_exact(&mut length[..1]) {
                let kind = length[0];
                stream.read_exact(&mut length).unwrap();
                let mut body = vec![0; u32::from_be_bytes(length) as usize - 4];
                stream.read_exact(&mut body).unwrap();
                if kind == b'X' {
                    break;
                }
                assert_eq!(kind, b'Q');
                let query = std::str::from_utf8(body.strip_suffix(&[0]).unwrap()).unwrap();
                calls.push(query.to_owned());
                let (tag, status) = if query.starts_with("BEGIN") {
                    transaction_open = true;
                    ("BEGIN".into(), b"T")
                } else if query.starts_with("SET LOCAL ") {
                    ("SET".into(), b"T")
                } else if query.starts_with("LOCK TABLE ") {
                    ("LOCK TABLE".into(), b"T")
                } else if matches!(query, "COMMIT" | "ROLLBACK") {
                    transaction_open = false;
                    (query.into(), b"I")
                } else {
                    let mut records = Vec::new();
                    if query.starts_with("SELECT count(*)=") {
                        records.push(vec!["t".into()]);
                    } else if query.starts_with("SELECT c.relname::pg_catalog.text") {
                        // #874's shared reader additionally binds exact
                        // relation identities before/after its lock.
                        records.push(vec!["config".into(), "11".into(), "t".into()]);
                        records.push(vec!["configsave".into(), "12".into(), "t".into()]);
                    } else if query.starts_with("SELECT DISTINCT filename") {
                        records.extend(staged.keys().map(|name| vec![name.clone()]));
                    } else {
                        assert!(query.starts_with("SELECT filename"));
                        let table = if query.ends_with("public.configsave") {
                            &staged
                        } else {
                            assert!(query.ends_with("public.config"));
                            &active
                        };
                        let projection = query.split(" FROM ONLY ").next().unwrap();
                        for (name, bytes) in table {
                            let hex = super::super::encode_hex_lower(bytes);
                            let candidates = [
                                ("filename", name.clone()),
                                ("partno", "0".into()),
                                ("datasize", bytes.len().to_string()),
                                ("encode(", hex),
                                ("octet_length(", bytes.len().to_string()),
                            ];
                            let mut fields = candidates
                                .into_iter()
                                .filter_map(|(token, value)| {
                                    projection.find(token).map(|offset| (offset, value))
                                })
                                .collect::<Vec<_>>();
                            fields.sort_by_key(|(offset, _)| *offset);
                            records.push(fields.into_iter().map(|(_, value)| value).collect());
                        }
                    }
                    for row in &records {
                        data_row(&mut stream, row);
                    }
                    (
                        format!("SELECT {}", records.len()),
                        if transaction_open { b"T" } else { b"I" },
                    )
                };
                message(&mut stream, b'C', format!("{tag}\0").as_bytes());
                message(&mut stream, b'Z', status);
            }
            calls
        });
        let result = read(
            &SqlExec::detached("local PostgreSQL synthetic fixture"),
            "synthetic",
            None,
            Some(&target),
        );
        let _ = finished.send(());
        (result, worker.join().unwrap())
    }

    #[test]
    fn postgres_fixture_can_finish_on_refusal_before_connecting() {
        let (result, calls) = pg_fixture_read(
            BTreeMap::new(),
            BTreeMap::new(),
            |_, _, _, _| -> Result<()> { anyhow::bail!("refused before connection") },
        );
        assert_eq!(result.unwrap_err().to_string(), "refused before connection");
        assert!(calls.is_empty());
    }

    #[test]
    fn config_check_postgres_reads_complete_preparation_under_one_snapshot() {
        let _engine = ibcmd_cancel::engine();
        use super::super::config_check::capture_local;
        for profile in ["2.20", "2.21"] {
            let active = rows(profile, uuid::Uuid::from_u128(1));
            let stage = rows(profile, uuid::Uuid::from_u128(2));
            for (stored, prepared) in [
                (BTreeMap::new(), BTreeMap::new()),
                (active.clone(), BTreeMap::new()),
                (active.clone(), stage.clone()),
                (BTreeMap::new(), stage.clone()),
            ] {
                let nonempty = !stored.is_empty() || !prepared.is_empty();
                let (result, calls) = pg_fixture_read(stored, prepared, |_, _, file, target| {
                    capture_local(file, target)
                });
                let result = result.unwrap();
                if nonempty {
                    assert_eq!(result.source_version.as_str(), profile);
                }
                assert_eq!(
                    calls
                        .iter()
                        .filter(|sql| sql.starts_with("SELECT filename::text"))
                        .count(),
                    2
                );
                assert_eq!(calls.last().unwrap(), "COMMIT");
                assert!(
                    calls
                        .iter()
                        .any(|sql| sql == "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
                );
            }
            let mut partial = stage.clone();
            partial.remove("root");
            let (malformed, calls) =
                pg_fixture_read(BTreeMap::new(), partial, |_, _, file, target| {
                    capture_local(file, target)
                });
            assert!(malformed.is_err());
            // The stopped read still finished the immutable snapshot normally.
            assert_eq!(calls.last().unwrap(), "COMMIT");
        }
    }

    #[test]
    fn data_separation_postgres_uses_one_checked_settled_snapshot() {
        let _engine = ibcmd_cancel::engine();
        for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
            let active = super::super::data_separation::tests::fixture(profile, dialect);
            let (listed, calls) =
                pg_fixture_read(active.clone(), BTreeMap::new(), read_separator_list);
            assert_eq!(listed.unwrap(), ["ZРазделитель", "ASeparator"]);
            assert_eq!(calls.last().map(String::as_str), Some("COMMIT"));
            assert!(calls.iter().all(|query| query.starts_with("SELECT")
                || query.starts_with("BEGIN")
                || query.starts_with("LOCK TABLE")
                || query.starts_with("SET LOCAL")
                || query == "COMMIT"));
            let (refused, calls) = pg_fixture_read(active.clone(), active, read_separator_list);
            assert!(refused.is_err());
            assert_eq!(calls.last().map(String::as_str), Some("ROLLBACK"));
            assert!(
                !calls
                    .iter()
                    .any(|query| query.starts_with("SELECT filename")
                        && query.ends_with("public.configsave"))
            );
        }
    }

    #[test]
    fn generation_id_postgres_uses_complete_shared_snapshot_for_both_profiles() {
        let _engine = ibcmd_cancel::engine();
        let initial = uuid::Uuid::from_u128(1);
        let later = uuid::Uuid::from_u128(2);
        for profile in ["2.20", "2.21"] {
            let active = rows(profile, initial);
            let staged = rows(profile, later);
            let (empty, _) = pg_fixture(BTreeMap::new(), BTreeMap::new());
            assert_eq!(empty.unwrap(), "0".repeat(40));
            let (stored, calls) = pg_fixture(active.clone(), BTreeMap::new());
            assert_eq!(
                stored.unwrap(),
                super::super::config_dump_info::config_version(initial)
            );
            assert_eq!(calls.last().map(String::as_str), Some("COMMIT"));
            let (selected, calls) = pg_fixture(active.clone(), staged.clone());
            assert_eq!(
                selected.unwrap(),
                super::super::config_dump_info::config_version(later)
            );
            assert_eq!(calls.last().map(String::as_str), Some("COMMIT"));
            let (first, _) = pg_fixture(BTreeMap::new(), staged);
            assert_eq!(
                first.unwrap(),
                super::super::config_dump_info::config_version(later)
            );
            let mut malformed = active;
            malformed.insert("version".into(), vec![42]);
            assert!(pg_fixture(malformed, BTreeMap::new()).0.is_err());
        }
    }

    #[test]
    fn generation_id_refuses_incomplete_or_aliased_physical_headers() {
        use super::super::ConfigRowHeader;
        let header = |name: &str, part, size| ConfigRowHeader {
            file_name: name.into(),
            part_no: part,
            data_size: size,
        };
        for invalid in [
            vec![header("a", 1, 3)],
            vec![header("a", 0, 3), header("a", 0, 3)],
            vec![header("a", 0, 3), header("a", 1, 4)],
            vec![header("a", 0, 3), header("A", 0, 3)],
            vec![header("a", 0, -1)],
        ] {
            assert!(checked_generation_headers(&invalid).is_err());
        }
        assert_eq!(
            checked_generation_headers(&[header("a", 1, 3), header("a", 0, 3)]).unwrap()["a"],
            3
        );
    }
}

/// Never replace the source database with the saved CF, including through
/// alternate paths, hard links or symlinks to the same physical file.
fn refuse_source_output(source: &Path, output: &Path) -> Result<()> {
    let output_file = match std::fs::File::open(output) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("open save output {}", output.display()));
        }
    };
    let source_path = ibcmd_filedb::data_file(source);
    let source_file = std::fs::File::open(&source_path)
        .with_context(|| format!("open source infobase {}", source_path.display()))?;
    if ibcmd_compiler::file_identity::file_identity(&source_file)
        .context("identify source infobase")?
        == ibcmd_compiler::file_identity::file_identity(&output_file)
            .context("identify save output")?
    {
        bail!(
            "save output identifies the source infobase data file: {}",
            output.display()
        );
    }
    Ok(())
}

/// The rows `Config` of `database` publishes -- with a completed stage of
/// `ConfigSave` over it when `main_configuration` -- each whole. A flattened
/// file view retains its original CONFIG names for unfinished-operation checks.
fn published_rows(
    sql: &crate::sql::SqlExec,
    database: &str,
    main_configuration: bool,
    stored_names: Option<&BTreeSet<String>>,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<PublishedRows> {
    check()?;
    let table = MssqlConfigurationTableRole::Current.sql_name();
    let (headers, _) =
        effective_headers(sql, database, table, main_configuration, stored_names, None)?;
    let overlay = dynamic_generation::storage_generation_overlay_for(database, table);
    let staged = overlay
        .as_ref()
        .and_then(|overlay| overlay.staged_names().map(BTreeSet::len))
        .unwrap_or(0);
    let generation_aliases = overlay
        .as_ref()
        .map_or(0, |overlay| overlay.renames().len());

    let mut names = BTreeSet::new();
    let mut multi_part = BTreeSet::new();
    let mut left_out = BTreeSet::new();
    for header in &headers {
        check()?;
        if header.file_name == DYNAMIC_UPDATE_MARKER_ROW {
            left_out.insert(header.file_name.clone());
            continue;
        }
        if header.part_no > 0 {
            multi_part.insert(header.file_name.clone());
        }
        names.insert(header.file_name.clone());
    }
    let rows = read_rows(sql, database, table, &headers, &names, check)?;
    Ok(PublishedRows {
        rows,
        staged,
        generation_aliases,
        multi_part: multi_part.len(),
        left_out: left_out.into_iter().collect(),
    })
}

fn effective_headers(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    main_configuration: bool,
    stored_names: Option<&BTreeSet<String>>,
    census: Option<PhysicalGenerationCensus>,
) -> Result<(Vec<super::ConfigRowHeader>, bool)> {
    let (stored, checked_stage) = match census {
        Some(census) => (census.config, Some(census.configsave)),
        None => (
            fetch_row_headers(sql, database, table, &BTreeSet::new())?,
            None,
        ),
    };
    let stored_empty = match stored_names {
        Some(names) => {
            refuse_unfinished_operation(names.iter().map(String::as_str))?;
            names.is_empty()
        }
        None => {
            refuse_unfinished_operation(stored.iter().map(|row| row.file_name.as_str()))?;
            stored.is_empty()
        }
    };
    let headers = match checked_stage {
        Some(stage_headers) => super::install_storage_overlay_with_stage_headers(
            sql,
            database,
            table,
            stored,
            stage_headers,
        )?,
        None => install_storage_overlay(
            sql,
            database,
            table,
            &BTreeSet::new(),
            stored,
            main_configuration,
        )?,
    };
    Ok((headers, stored_empty))
}

/// A table that holds the rows of an operation the platform did not finish
/// is no configuration to save: the apply refuses it for the same names and
/// sends it to `config repair` (`mssql_config_apply`, `UNFINISHED_NAMES`).
pub(super) fn refuse_unfinished_operation<'a>(
    stored: impl IntoIterator<Item = &'a str>,
) -> Result<()> {
    let unfinished = stored
        .into_iter()
        .filter(|name| {
            ibcmd_config_apply::mssql_config_apply::sqlgen::UNFINISHED_NAMES
                .iter()
                .any(|marker| name.eq_ignore_ascii_case(marker))
                || name.to_ascii_lowercase().ends_with(STAGE_NEW_SUFFIX)
        })
        .collect::<BTreeSet<_>>();
    if unfinished.is_empty() {
        return Ok(());
    }
    bail!(
        "в таблице Config остались строки незавершенной операции ({}); сначала выполните `ibcmd infobase config repair`",
        unfinished.into_iter().collect::<Vec<_>>().join(", ")
    )
}

/// Every row of `names`, assembled from its parts. The batches are the
/// export's (contiguous names, bounded bytes); a batch is read by its name
/// range, which the server compares in its own collation, so a row the range
/// left out (or brought in from another batch) is read again by name.
fn read_rows(
    sql: &crate::sql::SqlExec,
    database: &str,
    table: &str,
    headers: &[super::ConfigRowHeader],
    names: &BTreeSet<String>,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    check()?;
    let mut rows = BTreeMap::new();
    for batch in build_dump_file_name_batches(headers, names) {
        check()?;
        let batch = batch.into_iter().collect::<BTreeSet<_>>();
        for row in fetch_binary_rows(sql, database, table, &batch, true)? {
            check()?;
            if batch.contains(&row.file_name) {
                rows.insert(row.file_name, row.binary);
            }
        }
    }
    let mut missing = BTreeSet::new();
    for name in names {
        check()?;
        if !rows.contains_key(name) {
            missing.insert(name.clone());
        }
    }
    if !missing.is_empty() {
        check()?;
        for row in fetch_binary_rows(sql, database, table, &missing, false)? {
            check()?;
            if missing.contains(&row.file_name) {
                rows.insert(row.file_name, row.binary);
            }
        }
    }
    for name in names {
        check()?;
        if !rows.contains_key(name) {
            bail!("the row {name} of {database}.{table} is listed but could not be read");
        }
    }
    Ok(rows)
}

/// What [`write_rows_cf`] published.
#[derive(Debug, Clone, Copy)]
#[doc(hidden)]
pub struct RowsCf {
    pub elements: usize,
    pub packed_bytes: u64,
    pub storage_word: u32,
    pub bytes_written: u64,
}

/// Writes `rows` (file name -> stored bytes) as a Format15 `.cf` at `output`:
/// one element per row in byte order of the names, the bytes as they are.
///
/// The bootstrap publication does the work (`ibcmd_cf::bootstrap`): every
/// element must be one complete raw-deflate stream and `root`, `version` and
/// `versions` must be there before a byte is written; the file is written
/// beside `output`, reopened and compared element by element, and only then
/// takes the name. An existing `output` is refused unless `overwrite`, which
/// replaces it only once the new file is complete.
#[doc(hidden)]
pub fn write_rows_cf(
    rows: BTreeMap<String, Vec<u8>>,
    output: &Path,
    overwrite: bool,
) -> Result<RowsCf> {
    write_rows_cf_with_policy(
        rows,
        output,
        overwrite,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

/// Normal database-row save can explicitly select Source accounting. The
/// caller owns the already resolved configuration rows; neither their size
/// nor compression ratio changes their meaning. The bounded compatibility
/// entry point stays bounded, and both routes keep exact format validation.
#[doc(hidden)]
pub fn write_rows_cf_with_policy(
    rows: BTreeMap<String, Vec<u8>>,
    output: &Path,
    overwrite: bool,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<RowsCf> {
    let (patch, storage_word, elements, packed_bytes) =
        prepare_rows_container(rows, policy, check)?;
    let profile = BootstrapCfProfile::new(
        Revision::Format15,
        storage_word,
        StorageProfileId::parse(STORAGE_PROFILE)?,
    );
    let limits = ResourceLimits::for_input_bytes(packed_bytes);
    let report = publish(patch, profile, output, limits, overwrite, policy, check)?;
    Ok(RowsCf {
        elements,
        packed_bytes,
        storage_word,
        bytes_written: report.published_bytes,
    })
}

/// Save an independently verified exact active CFE graph. Source policy and
/// no-clobber publication are fixed for this route, never inferred from CF.
#[doc(hidden)]
pub fn write_rows_cfe_with_policy(
    rows: BTreeMap<String, Vec<u8>>,
    output: &Path,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    custody: &mut dyn BootstrapPublicationCustody,
) -> Result<(RowsCf, Option<String>)> {
    write_verified_package_with_policy(rows, output, check, custody, true)
}

/// Publish complete independently verified ordinary CF rows with Source
/// accounting and the same exclusive output custody used for a saved CFE.
#[doc(hidden)]
pub fn write_rows_cf_guarded_with_policy(
    rows: BTreeMap<String, Vec<u8>>,
    output: &Path,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    custody: &mut dyn BootstrapPublicationCustody,
) -> Result<(RowsCf, Option<String>)> {
    write_verified_package_with_policy(rows, output, check, custody, false)
}

fn write_verified_package_with_policy(
    rows: BTreeMap<String, Vec<u8>>,
    output: &Path,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    custody: &mut dyn BootstrapPublicationCustody,
    extension: bool,
) -> Result<(RowsCf, Option<String>)> {
    let policy = SourceOperationPolicy::Source;
    let (patch, storage_word, elements, packed_bytes) =
        prepare_rows_container(rows, policy, check)?;
    let profile = BootstrapCfProfile::new(
        Revision::Format15,
        storage_word,
        StorageProfileId::parse(STORAGE_PROFILE)?,
    );
    let profile = if extension {
        profile.with_extension()
    } else {
        profile
    };
    let report = publish_bootstrap_patch_new_guarded_with_policy(
        patch,
        profile,
        output,
        ResourceLimits::for_input_bytes(packed_bytes),
        policy,
        check,
        custody,
    )?;
    Ok((
        RowsCf {
            elements,
            packed_bytes,
            storage_word,
            bytes_written: report.receipt.published_bytes,
        },
        report.cleanup_warning,
    ))
}

fn prepare_rows_container(
    rows: BTreeMap<String, Vec<u8>>,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<(StoragePatch, u32, usize, u64)> {
    check()?;
    let elements = rows.len();
    let storage_word =
        u32::try_from(elements).map_err(|_| anyhow!("{elements} rows do not fit one container"))?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(elements)
        .map_err(|error| StorageBuildError::AllocationFailed {
            resource: "CF save patch entries",
            reason: error.to_string(),
        })?;
    let mut packed_bytes = 0_u64;
    for (name, bytes) in rows {
        check()?;
        packed_bytes = packed_bytes
            .checked_add(u64::try_from(bytes.len()).context("CF row length does not fit u64")?)
            .context("CF packed row lengths do not fit u64")?;
        let key = StorageKey::new_with_policy(&name, policy, check)
            .with_context(|| format!("row name {name}"))?;
        let mut provenance = String::new();
        let prefix = "config-save:";
        let provenance_len = prefix
            .len()
            .checked_add(name.len())
            .context("CF row provenance length overflow")?;
        provenance
            .try_reserve_exact(provenance_len)
            .map_err(|error| StorageBuildError::AllocationFailed {
                resource: "CF save row provenance",
                reason: error.to_string(),
            })?;
        provenance.push_str(prefix);
        provenance.push_str(&name);
        entries.push(StoragePatchEntry::new(
            StoragePatchTarget::new(
                key,
                MultipartIdentity::single(),
                StorageProvenance::from_owned_with_policy(provenance, policy, check)?,
            ),
            StoragePatchOutcome::compiled_with_source_policy(bytes, policy, check)
                .with_context(|| format!("row {name}"))?,
        ));
    }
    check()?;
    let patch = if policy == SourceOperationPolicy::Bounded {
        // Preserve the compatibility route's input-proportional heap limit.
        let budget = usize::try_from(packed_bytes)
            .unwrap_or(usize::MAX)
            .saturating_mul(2);
        StoragePatch::with_retained_byte_limit(entries, budget)?
    } else {
        // The patch retains the owned payloads without another copy or a
        // synthetic quota, but still validates and accounts for every entry.
        StoragePatch::from_owned_entries(entries, policy, check)?
    };
    Ok((patch, storage_word, elements, packed_bytes))
}

fn publish(
    patch: StoragePatch,
    profile: BootstrapCfProfile,
    output: &Path,
    limits: ResourceLimits,
    overwrite: bool,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<ibcmd_cf::bootstrap::AtomicBootstrapReport> {
    let failed = |error: ibcmd_cf::bootstrap::BootstrapError| {
        if policy == SourceOperationPolicy::Bounded {
            // Keep the compatibility entry point's established diagnostic.
            anyhow!(
                "не удалось записать файл конфигурации {}: {error}",
                output.display()
            )
        } else {
            anyhow::Error::new(error).context(format!(
                "не удалось записать файл конфигурации {}",
                output.display()
            ))
        }
    };
    check()?;
    if output.is_dir() {
        bail!("{} является каталогом, а не файлом", output.display());
    }
    if !overwrite || !output.exists() {
        return publish_bootstrap_patch_new_with_policy(
            patch, profile, output, limits, policy, check,
        )
        .map_err(failed);
    }
    // The new file is published under a name of its own beside the old one
    // and then renamed over it: the old file stays whole until the new one
    // is complete and checked.
    let file_name = output
        .file_name()
        .ok_or_else(|| anyhow!("{} names no file", output.display()))?;
    let mut aside = std::ffi::OsString::from(".");
    aside.push(file_name);
    // Concurrent saves never delete or overwrite each other's staging names.
    aside.push(format!(".ibcmd-rs-save-{}", uuid::Uuid::new_v4()));
    let aside = output.with_file_name(aside);
    let report =
        publish_bootstrap_patch_new_with_policy(patch, profile, &aside, limits, policy, check)
            .map_err(failed)?;
    let mut cleanup = PublishedAside(Some(aside));
    // The bootstrap sibling is complete, reopened and checked, but replacing
    // the requested destination is this operation's only commit point.
    check()?;
    if let Err(error) = std::fs::rename(cleanup.0.as_ref().expect("owned sibling"), output) {
        return Err(error).with_context(|| format!("не удалось заменить {}", output.display()));
    }
    cleanup.0 = None;
    Ok(report)
}

struct PublishedAside(Option<PathBuf>);

impl Drop for PublishedAside {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            // This guard only exists after successful exclusive publication
            // of our own sibling by the bootstrap writer.
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_cf::archive::{decode_packed_archive, decode_packed_archive_with_policy};
    use std::{fs, io::Write};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("ibcmd-config-save-source-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn native_rows() -> BTreeMap<String, Vec<u8>> {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/external/config_compat/c10_e27/input.cf");
        let archive = decode_packed_archive(
            fs::File::open(fixture).unwrap(),
            ResourceLimits::default(),
            StorageProfileId::parse(STORAGE_PROFILE).unwrap(),
        )
        .unwrap();
        let (_, _, entries) = archive.into_parts();
        entries
            .into_iter()
            .map(|entry| entry.into_parts())
            .collect()
    }

    fn long_text_rows() -> BTreeMap<String, Vec<u8>> {
        let mut rows = native_rows();
        // Native required records remain unchanged. A deliberately repetitive
        // authored comment is ordinary text, not a malformed DEFLATE stream.
        let line = b"// Documentation of this generated module is deliberately long.\r\n";
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        for _ in 0..39_800 {
            encoder.write_all(line).unwrap();
        }
        let packed = encoder.finish().unwrap();
        assert!(line.len() * 39_800 > 200 * packed.len());
        assert!(
            rows.insert("11111111-1111-4111-8111-111111111111.0".into(), packed)
                .is_none()
        );
        rows
    }

    #[test]
    fn source_rows_preserve_packed_bytes_and_native_storage_word_above_bounded_ratio() {
        let scratch = Scratch::new();
        let rows = long_text_rows();
        let bounded = scratch.0.join("bounded.cf");
        let error = write_rows_cf(rows.clone(), &bounded, false).unwrap_err();
        assert!(format!("{error:#}").contains("ratio"), "{error:#}");
        assert!(!bounded.exists());

        let output = scratch.0.join("source.cf");
        let written = write_rows_cf_with_policy(
            rows.clone(),
            &output,
            false,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(written.elements, rows.len());
        assert_eq!(written.storage_word as usize, rows.len());
        assert_eq!(written.bytes_written, fs::metadata(&output).unwrap().len());
        assert_eq!(
            written.packed_bytes,
            rows.values().map(|bytes| bytes.len() as u64).sum::<u64>()
        );
        let reopened = decode_packed_archive_with_policy(
            fs::File::open(&output).unwrap(),
            ResourceLimits::default(),
            StorageProfileId::parse(STORAGE_PROFILE).unwrap(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(reopened.metadata().revision(), Revision::Format15);
        assert_eq!(reopened.metadata().storage_version() as usize, rows.len());
        assert_eq!(
            reopened
                .entries()
                .iter()
                .map(|entry| (entry.name(), entry.payload()))
                .collect::<Vec<_>>(),
            rows.iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn source_rows_refuse_invalid_parts_no_clobber_and_cancel_before_replace() {
        let scratch = Scratch::new();
        let output = scratch.0.join("configuration.cf");
        let rows = long_text_rows();
        let save = |rows, overwrite| {
            write_rows_cf_with_policy(
                rows,
                &output,
                overwrite,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
        };

        fs::write(&output, b"previous complete output").unwrap();
        assert!(save(rows.clone(), false).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"previous complete output");
        let mut missing = rows.clone();
        missing.remove("versions");
        assert!(save(missing, true).is_err());
        let mut invalid = rows.clone();
        invalid
            .get_mut("version")
            .unwrap()
            .extend(b"trailing bytes");
        assert!(save(invalid, true).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"previous complete output");
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);

        let error = write_rows_cf_with_policy(
            rows.clone(),
            &output,
            true,
            SourceOperationPolicy::Source,
            &mut || {
                // The new sibling has been successfully published and validated;
                // the requested output must still be the old file at this point.
                if fs::read_dir(&scratch.0).unwrap().any(|entry| {
                    entry
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".configuration.cf.ibcmd-rs-save-")
                }) {
                    Err(StorageBuildError::Interrupted(
                        "cancel before replace".into(),
                    ))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("cancel before replace"),
            "{error:#}"
        );
        assert_eq!(fs::read(&output).unwrap(), b"previous complete output");
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);

        save(rows, true).unwrap();
        assert_ne!(fs::read(&output).unwrap(), b"previous complete output");
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
    }

    #[test]
    fn source_rows_match_bounded_wire_and_cancel_before_new_publication() {
        let scratch = Scratch::new();
        let bounded = scratch.0.join("bounded.cf");
        let source = scratch.0.join("source.cf");
        let rows = native_rows();
        write_rows_cf(rows.clone(), &bounded, false).unwrap();
        write_rows_cf_with_policy(
            rows,
            &source,
            false,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(fs::read(&bounded).unwrap(), fs::read(&source).unwrap());
        fs::remove_file(bounded).unwrap();
        fs::remove_file(source).unwrap();

        let output = scratch.0.join("cancelled.cf");
        let error = write_rows_cf_with_policy(
            long_text_rows(),
            &output,
            false,
            SourceOperationPolicy::Source,
            &mut || {
                if fs::read_dir(&scratch.0)
                    .unwrap()
                    .any(|entry| entry.unwrap().metadata().unwrap().len() > 0)
                {
                    Err(StorageBuildError::Interrupted(
                        "cancel during temporary write".into(),
                    ))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert!(error.chain().any(|cause| matches!(cause.downcast_ref::<StorageBuildError>(), Some(StorageBuildError::Interrupted(reason)) if reason == "cancel during temporary write")), "{error:#}");
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);

        let racing = scratch.0.join("racing.cf");
        let result = write_rows_cf_with_policy(
            long_text_rows(),
            &racing,
            false,
            SourceOperationPolicy::Source,
            &mut || {
                if !racing.exists()
                    && fs::read_dir(&scratch.0)
                        .unwrap()
                        .any(|entry| entry.unwrap().metadata().unwrap().len() > 0)
                {
                    fs::write(&racing, b"independently published output").unwrap();
                }
                Ok(())
            },
        );
        assert!(result.is_err());
        assert_eq!(fs::read(racing).unwrap(), b"independently published output");
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
    }

    #[test]
    fn an_unfinished_operation_is_refused_by_name() {
        assert!(refuse_unfinished_operation(["root", "version", "versions", "a.0"]).is_ok());
        for marker in [
            "commit",
            "deleted",
            "dbStruFinal",
            "a.0.new",
            "Commit",
            "DELETED",
            "a.0.NEW",
        ] {
            let error = refuse_unfinished_operation(["root", marker])
                .unwrap_err()
                .to_string();
            assert!(error.contains(marker), "{error}");
            assert!(error.contains("config repair"), "{error}");
        }
    }
}
