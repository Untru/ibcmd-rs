//! Ordinary `infobase config load <file.cf>` and the separate offline
//! `mssql-load-config --script-only` research renderer (Untru/ibcmd-rs#353).
//! The normal load reads a held ordinary SQL Server preimage, derives the
//! destination-specific removal list and publishes only ConfigSave through
//! a dedicated temporary stage and explicit verified transaction. The
//! research renderer still writes its bounded bulk rows and scripts.
//!
//! The rows are the container's records, one per element, in the
//! container's order, each element's packed bytes as they are: the inverse of
//! `mssql_dump::config_save`, on the same evidence -- an element of a `.cf` is
//! the raw-deflate stream a `Config` row stores, which the platform keeps byte
//! for byte through `config load`, `config apply` and `config save --db`
//! (`tests/fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/manifest.json`,
//! `reattested`). Ordinary database load converts the measured archive
//! versions envelope to its complete database inventory; script-only
//! extraction retains the original bytes. A row over the platform's part size is cut into parts
//! (`write_bulk_stage_rows`, `CONFIG_ROW_PART_BYTES`), each part carrying the
//! whole row's `DataSize`, as its own import writes it. The file replaces the
//! whole main configuration, so the apply script is the base-free stage's: it
//! empties `ConfigSave` and inserts every row, `root`, `version` and
//! `versions` among them.

use std::path::{Path, PathBuf};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_apply_check::apply_check::roles::{DYNAMIC_MARKER, DYNAMIC_UPDATE_INFIX};
use ibcmd_cf::archive::decode_packed_archive_with_policy;
use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding, encode_payload_with_policy};
use ibcmd_config_apply::mssql_config_apply::sqlgen::UNFINISHED_NAMES;
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::limits::ResourceLimits;
use ibcmd_core::{source_policy::SourceOperationPolicy, storage::StorageBuildError};
use ibcmd_restructure::{
    brace::{NIL_UUID, parse_row_strict},
    configuration_service::{
        convert_cf_versions_for_database_with_check, parse_root_plain, parse_version_plain,
    },
    service_cache::configuration_rows::{DELETED, ROOT, STAGE_NEW_SUFFIX, VERSION, VERSIONS},
};
use serde::Serialize;

use crate::cli::MssqlLoadConfigArgs;
use crate::sql::SqlExec;

use super::{
    BulkStageRow, CONFIG_ROW_PART_BYTES, build_bulk_stage_prepare_sql, bulk_stage_part_count,
    bulk_stage_paths, bulk_stage_table_name, empty_stage::build_base_free_bulk_stage_apply_sql,
    write_bulk_stage_rows,
};

/// The rows a configuration's stage cannot do without; a `.cf` without them
/// is not a configuration (an extension's `.cfe` holds `configinfo`).
const REQUIRED_ROWS: [&str; 3] = [ROOT, VERSION, VERSIONS];

/// One row of the stage: a container element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfStageRow {
    pub file_name: String,
    /// The element's packed bytes: what `BinaryData` stores.
    pub blob: Vec<u8>,
}

/// What the scripts of a load hold.
#[derive(Debug, Clone, Serialize)]
pub struct LoadConfigReport {
    pub input: PathBuf,
    pub database: String,
    /// Rows staged: one per element of the file.
    pub rows: usize,
    /// `ConfigSave` rows they make (a row over the part size makes several).
    pub parts: usize,
    /// Rows written in more than one part.
    pub multi_part_rows: usize,
    pub packed_bytes: u64,
    /// Whether the file carries the stage's `deleted` row of its own.
    pub carries_deleted_row: bool,
    pub rows_file: PathBuf,
    pub scripts: Vec<PathBuf>,
    /// Always false: this version writes the scripts only.
    pub written_to_database: bool,
}

/// `mssql-load-config --script-only <file.cf>`.
pub fn load_config_command(args: &MssqlLoadConfigArgs) -> Result<LoadConfigReport> {
    if !args.script_only {
        bail!(
            "mssql-load-config writes the stage's rows file and scripts only (--script-only); \
             writing them into ConfigSave is not done by this version"
        );
    }
    if args.database.trim().is_empty() {
        bail!("--database names the database the scripts are written for");
    }
    let rows = cf_stage_rows(&args.input)?;
    let script_output = args.script_output.clone().unwrap_or_else(|| {
        std::env::temp_dir()
            .join("ibcmd-rs")
            .join(format!("{}_load.sql", args.database))
    });
    write_stage_scripts(&args.input, &rows, &args.database, &script_output)
}

/// The rows a load of the `.cf` at `path` stages: one per element, in the
/// container's order, every element a complete raw-deflate stream (checked
/// under the reader's limits, so a damaged file is refused by element name
/// before anything is written).
pub fn cf_stage_rows(path: &Path) -> Result<Vec<CfStageRow>> {
    read_stage_rows(path, SourceOperationPolicy::Bounded, &mut || Ok(()))
}

fn read_stage_rows(
    path: &Path,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<CfStageRow>> {
    check()?;
    let file =
        fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let length = file
        .metadata()
        .with_context(|| format!("failed to read {}", path.display()))?
        .len();
    let limits = ResourceLimits::for_input_bytes(length);
    let archive = decode_packed_archive_with_policy(
        file,
        limits,
        StorageProfileId::parse("storage:cf-cli")?,
        policy,
        check,
    )
    .with_context(|| format!("{} could not be read as a complete .cf", path.display()))?;
    let (_, _, entries) = archive.into_parts();
    for required in REQUIRED_ROWS {
        if !entries.iter().any(|entry| entry.name() == required) {
            bail!(
                "{} holds no `{required}` element: it is not a configuration file",
                path.display()
            );
        }
    }
    let mut decoder = PayloadDecoder::with_policy(limits, policy);
    let mut rows = Vec::new();
    rows.try_reserve_exact(entries.len())
        .map_err(|error| StorageBuildError::AllocationFailed {
            resource: "CF load stage rows",
            reason: error.to_string(),
        })?;
    for entry in entries {
        decoder
            .verify_with_check(PayloadEncoding::RawDeflate, entry.payload(), check)
            .with_context(|| {
                format!(
                    "element {} of {} could not be completely verified",
                    entry.name(),
                    path.display()
                )
            })?;
        let (file_name, blob) = entry.into_parts();
        rows.push(CfStageRow { file_name, blob });
    }
    check()?;
    Ok(rows)
}

/// The rows `config load` stages from the file at `path`: its elements but
/// an archived `deleted` (a platform's `config save` of an unapplied import
/// writes the stage's list into the file); the load stages the list for its
/// own target instead. This is the normal Source path, and the only boundary
/// that expands a measured archive versions map into database identities.
pub fn cf_load_rows(path: &Path) -> Result<Vec<CfStageRow>> {
    let mut cancelled = None;
    let result = cf_load_rows_with_check(path, &mut || {
        crate::cancel::check().map_err(|error| {
            let message = error.to_string();
            cancelled = Some(error);
            StorageBuildError::Interrupted(message)
        })
    });
    match (result, cancelled) {
        (Err(error), Some(cancelled)) => Err(anyhow::Error::new(cancelled).context(error)),
        (result, _) => result,
    }
}

fn cf_load_rows_with_check(
    path: &Path,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<CfStageRow>> {
    let mut rows = read_stage_rows(path, SourceOperationPolicy::Source, check)?;
    let mut physical = BTreeSet::new();
    for row in &rows {
        check()?;
        require_ordinary_archive_row(&row.file_name)?;
        ensure!(
            physical.insert(row.file_name.to_lowercase()),
            "CF contains case-colliding row names"
        );
    }
    ensure!(
        !physical.contains("configinfo") && !physical.contains("copyinfo"),
        "ordinary CF load requires a main configuration archive"
    );
    rows.retain(|row| row.file_name != DELETED);
    // Root, descriptor and version bind the load to an ordinary measured
    // main configuration, not an unrelated archive with three service names.
    let find = |name: &str| {
        rows.iter()
            .find(|row| row.file_name.eq_ignore_ascii_case(name))
            .with_context(|| format!("CF main configuration has no `{name}` row"))
    };
    let mut decoder =
        PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source);
    let root = decoder.decode_with_check(PayloadEncoding::RawDeflate, &find(ROOT)?.blob, check)?;
    let root = parse_root_plain(root.bytes())?;
    ensure!(
        root.configuration_uuid != NIL_UUID,
        "CF main configuration root identity is nil"
    );
    let descriptor = decoder.decode_with_check(
        PayloadEncoding::RawDeflate,
        &find(&root.configuration_uuid)?.blob,
        check,
    )?;
    let descriptor =
        parse_row_strict(descriptor.bytes()).context("CF main configuration descriptor")?;
    let facts = crate::metadata_model::root::export::configuration_service_facts(&descriptor)
        .context("CF main configuration descriptor ownership")?;
    ensure!(
        facts.uuid.eq_ignore_ascii_case(&root.configuration_uuid),
        "CF root and configuration descriptor identity differ"
    );
    let version =
        decoder.decode_with_check(PayloadEncoding::RawDeflate, &find(VERSION)?.blob, check)?;
    let version = parse_version_plain(version.bytes())?;
    ensure!(
        facts.compatibility == version.compatibility,
        "CF version and configuration descriptor compatibility differ"
    );
    // All non-service names must bind to their physical archive rows. Only the
    // archived removal marker is omitted and replaced for the destination.
    let names = rows.iter().map(|row| row.file_name.clone()).collect();
    let versions = rows
        .iter_mut()
        .find(|row| row.file_name == VERSIONS)
        .context("CF versions element disappeared before staging")?;
    let limits = ResourceLimits::for_input_bytes(versions.blob.len() as u64);
    let plain = decoder
        .decode_with_check(PayloadEncoding::RawDeflate, &versions.blob, check)
        .context("CF versions payload")?;
    let converted = convert_cf_versions_for_database_with_check(
        plain.bytes(),
        &names,
        &uuid::Uuid::new_v4().to_string(),
        &mut || check().map_err(Into::into),
    )?;
    versions.blob = encode_payload_with_policy(
        PayloadEncoding::RawDeflate,
        &converted,
        limits,
        SourceOperationPolicy::Source,
        check,
    )?;
    check()?;
    Ok(rows)
}

fn require_ordinary_archive_row(name: &str) -> Result<()> {
    // Only the exact measured archived removal marker is consumed. Its
    // case aliases would collide with the target-generated marker, not
    // become ordinary named metadata.
    if name.eq_ignore_ascii_case(DELETED) {
        ensure!(
            name == DELETED,
            "noncanonical archived removal marker {name}"
        );
        return Ok(());
    }
    let lower = name.to_ascii_lowercase();
    ensure!(
        !UNFINISHED_NAMES
            .iter()
            .any(|marker| name.eq_ignore_ascii_case(marker))
            && !lower.ends_with(STAGE_NEW_SUFFIX)
            && !name.eq_ignore_ascii_case(DYNAMIC_MARKER)
            && !lower.contains(DYNAMIC_UPDATE_INFIX),
        "ordinary CF contains unfinished or dynamic operation row {name}"
    );
    Ok(())
}

/// Writes `rows` as the bulk stage of `database`: the rows file and the two
/// scripts, beside `script_output` (named as `mssql-stage-source-objects`
/// names them).
pub fn write_stage_scripts(
    input: &Path,
    rows: &[CfStageRow],
    database: &str,
    script_output: &Path,
) -> Result<LoadConfigReport> {
    let bulk = rows
        .iter()
        .map(|row| BulkStageRow {
            file_name: &row.file_name,
            requires_config_row: false,
            blob: &row.blob,
        })
        .collect::<Vec<_>>();
    let (rows_path, prepare_path, apply_path) =
        bulk_stage_paths(Some(&script_output.to_path_buf()), database);
    if let Some(parent) = rows_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let table = bulk_stage_table_name(database);
    let parts = bulk_stage_part_count(&bulk);
    write_bulk_stage_rows(&rows_path, &bulk)?;
    fs::write(&prepare_path, build_bulk_stage_prepare_sql(&table))
        .with_context(|| format!("failed to write {}", prepare_path.display()))?;
    fs::write(
        &apply_path,
        build_base_free_bulk_stage_apply_sql(database, &table, parts),
    )
    .with_context(|| format!("failed to write {}", apply_path.display()))?;
    Ok(LoadConfigReport {
        input: input.to_path_buf(),
        database: database.to_string(),
        rows: rows.len(),
        parts,
        multi_part_rows: rows
            .iter()
            .filter(|row| row.blob.len() > CONFIG_ROW_PART_BYTES)
            .count(),
        packed_bytes: rows.iter().map(|row| row.blob.len() as u64).sum(),
        carries_deleted_row: rows.iter().any(|row| row.file_name == "deleted"),
        rows_file: rows_path,
        scripts: vec![prepare_path, apply_path],
        written_to_database: false,
    })
}

/// What `infobase config load` wrote into a SQL Server database's stage.
#[derive(Debug, Clone, Serialize)]
pub struct DatabaseLoadReport {
    /// Elements of the file staged.
    pub rows: usize,
    /// Rows of `Config` the file does not hold, named by `deleted`.
    pub deleted: usize,
    pub config_save_rows_before: i64,
    pub config_save_rows_after: i64,
    #[serde(skip)]
    pub(crate) expected_stage: ibcmd_config_apply::snapshot::StageIdentity,
}

/// Ordinary load holds an exact core preimage and writes only ConfigSave.
/// The research `--script-only` renderer remains separate.
pub fn load_into_database(
    sql: &SqlExec,
    database: &str,
    input: &Path,
) -> Result<DatabaseLoadReport> {
    let rows = cf_load_rows(input)?;
    let client = sql
        .client()
        .context("ordinary CF load requires the built-in dedicated SQL Server client")?;
    load_with_client(client, database, rows, &mut || {
        crate::cancel::check().map_err(Into::into)
    })
}

fn load_with_client(
    client: &dyn crate::sql::SqlClient,
    database: &str,
    rows: Vec<CfStageRow>,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<DatabaseLoadReport> {
    let row_count = rows.len();
    let entries = rows
        .into_iter()
        .map(|row| (row.file_name, row.blob))
        .collect();
    let (stage, deleted, before) = stage_with_client(
        client,
        database,
        |source| crate::file_infobase::plan_cf_stage_entries(&source.active, entries),
        check,
        &mut || Ok(()),
    )?;
    Ok(DatabaseLoadReport {
        rows: row_count,
        deleted,
        config_save_rows_before: i64::try_from(before)?,
        config_save_rows_after: i64::try_from(stage.rows.len())?,
        expected_stage: stage.expected_stage,
    })
}

/// Commit an ordinary, independently planned ConfigSave postimage. The
/// planner receives the exact held physical preimage. The writing transaction
/// rebinds every represented row and relation identity, and the dedicated
/// precommit observer checks the entire postimage. `check` is a cheap
/// cooperative checkpoint (also called per upload part); a held source
/// census need only be verified at the planned/durable boundaries, not
/// rescanned for every part of an arbitrarily large selected body.
pub(crate) fn stage_with_client<T>(
    client: &dyn crate::sql::SqlClient,
    database: &str,
    plan: impl FnOnce(
        &ibcmd_config_apply::snapshot::ConfigurationSnapshot,
    ) -> Result<(crate::file_infobase::Stage, T)>,
    check: &mut dyn FnMut() -> Result<()>,
    check_custody: &mut dyn FnMut() -> Result<()>,
) -> Result<(crate::file_infobase::Stage, T, usize)> {
    use crate::sql::{Dbms, LocalStage, ScriptVariables, SqlParam};
    use ibcmd_config_apply::mssql_config_apply::model::{quote_ident, quote_string};
    use ibcmd_config_apply::snapshot::mssql as snapshot;

    ensure!(
        client.dbms() == Dbms::SqlServer,
        "ordinary CF load requires SQL Server"
    );
    let database_ident = quote_ident(database)?;
    let scoped =
        |statement: &str| format!("EXEC sys.sp_executesql N'{}';\n", quote_string(statement));
    let prefix = format!(
        "USE {database_ident};\nSET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0;\nSET TRANSACTION ISOLATION LEVEL SERIALIZABLE;\nBEGIN TRANSACTION;\nDECLARE @cf_lock int;\nEXEC @cf_lock=sys.sp_getapplock @Resource=N'ibcmd-rs:config-apply',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0;\nIF @cf_lock<0 THROW 57340,'configuration publication lock is busy',1;\n"
    );
    let layout = format!(
        "{}\n{}\nIF EXISTS(SELECT 1 FROM sys.check_constraints WHERE parent_object_id=OBJECT_ID(N'dbo.ConfigSave',N'U') AND is_disabled=0) THROW 57341,'CF stage refuses unclassified INSERT constraints',1;\n",
        snapshot::CONFIGSAVE_LAYOUT_GUARD_SQL,
        YEAR_OFFSET_LAYOUT_GUARD_SQL,
    );
    // Do not read an externally routed or otherwise unclassified relation
    // through the pool. Admit all seven local table identities before locks,
    // recheck under locks, and read on this dedicated held session. The
    // eventual writing transaction binds these same IDs and all row bytes.
    let mut read_work = prefix.clone();
    read_work.push_str(&scoped(&layout));
    read_work.push_str(&capture_core_ids_sql());
    let mut read_locks = String::from("DECLARE @cf_read_count bigint;\n");
    for table in CORE_TABLES {
        read_locks.push_str(&format!("SELECT @cf_read_count=COUNT_BIG(*) FROM dbo.{table} WITH(TABLOCKX,HOLDLOCK) OPTION(EXPAND VIEWS);\n"));
    }
    // Compile table-dependent work only after the catalog admission executes.
    read_work.push_str(&scoped(&read_locks));
    read_work.push_str(&recheck_core_ids_sql());
    read_work.push_str(&scoped(&layout));
    let mut observed = None;
    client.run_script_with_precommit(&read_work, ScriptVariables::Refuse, &mut |session| {
        ensure!(observed.is_none(), "duplicate CF source observation");
        let identities = observe_core_ids(session)?;
        let source = snapshot::read_session(session, database)?;
        let offset = observe_year_offset(session)?;
        source.fingerprint()?;
        check()?;
        observed = Some((source, identities, offset));
        Ok(())
    })?;
    let (source, identities, offset) = observed.context("missing held CF source observation")?;
    ibcmd_config_apply::config_reset::require_ordinary_stage_context(&source)?;
    source.fingerprint()?;
    let (stage, planned) = plan(&source)?;
    check_custody()?;
    let before = source.staged.len();
    let after = stage.rows.len();
    let mut params = Vec::new();
    params.try_reserve_exact(after)?;
    for row in &stage.rows {
        check()?;
        ensure!(
            row.attributes == 0,
            "ordinary ConfigSave stage requires zero attributes"
        );
        params.push(vec![
            SqlParam::Text(&row.file_name),
            SqlParam::I64(i64::try_from(row.data_size)?),
            SqlParam::I32(i32::try_from(row.part_no)?),
            SqlParam::Binary(&row.binary),
        ]);
    }
    let stage_upload = LocalStage {
        create: "CREATE TABLE #ibcmd_cf_load (FileName nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL, DataSize bigint NOT NULL, PartNo int NOT NULL, BinaryData varbinary(max) NOT NULL, PRIMARY KEY(FileName,PartNo));",
        table: "#ibcmd_cf_load",
        columns: &["FileName", "DataSize", "PartNo", "BinaryData"],
        rows: &params,
    };
    let mut work = prefix;
    work.push_str(&scoped(&layout));
    work.push_str(&capture_core_ids_sql());
    for (name, id) in &identities {
        work.push_str(&format!("IF NOT EXISTS(SELECT 1 FROM @cf_core_ids WHERE Name=N'{}' AND Id={id}) THROW 57340,'CF source relation identity changed',1;\n",quote_string(name)));
    }
    work.push_str(&scoped(&snapshot::guard_sql(&source)?));
    // The exact singleton value and relation remain held until COMMIT.
    // DATEADD itself checks representability in datetime2; calculate the
    // publication clock before any durable mutation, not after a delete.
    work.push_str(&scoped(&format!(
        "DECLARE @cf_offset_count bigint;\nSELECT @cf_offset_count=COUNT_BIG(*) FROM dbo._YearOffset WITH(TABLOCKX,HOLDLOCK) OPTION(EXPAND VIEWS);\nIF @cf_offset_count<>1 OR NOT EXISTS(SELECT 1 FROM dbo._YearOffset WHERE Offset={offset}) THROW 57340,'_YearOffset changed since planning',1;\n"
    )));
    work.push_str(&recheck_core_ids_sql());
    work.push_str(&scoped(&layout));
    // Keep the typed clock in a session-local receipt outside the nested
    // sp_executesql scope, so the precommit observer independently reads the
    // actual timestamp rather than treating the first written row as proof.
    work.push_str(&format!("CREATE TABLE #ibcmd_cf_clock(Stamp datetime2(0) NOT NULL);\nINSERT #ibcmd_cf_clock VALUES(CONVERT(datetime2(0),DATEADD(year,{offset},SYSUTCDATETIME())));\n"));
    work.push_str(&scoped(&format!(
        "IF (SELECT COUNT_BIG(*) FROM #ibcmd_cf_load)<>{after} THROW 57340,'CF upload row count differs',1;\nIF (SELECT COUNT_BIG(*) FROM #ibcmd_cf_clock)<>1 THROW 57340,'CF stage clock receipt differs',1;\nDECLARE @cf_stamp datetime2(0)=(SELECT Stamp FROM #ibcmd_cf_clock);\nDELETE FROM dbo.ConfigSave;\nIF ROWCOUNT_BIG()<>{before} THROW 57340,'CF stage deletion count differs',1;\nINSERT INTO dbo.ConfigSave (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) SELECT FileName,@cf_stamp,@cf_stamp,0,DataSize,BinaryData,PartNo FROM #ibcmd_cf_load;\nIF ROWCOUNT_BIG()<>{after} THROW 57340,'CF stage insert count differs',1;\nIF EXISTS(SELECT 1 FROM dbo.ConfigSave WHERE Creation<>@cf_stamp OR Modified<>@cf_stamp) THROW 57340,'CF stage clock differs',1;\n"
    )));
    work.push_str(&scoped(&layout));
    client.run_local_stage_with_precommit(
        &stage_upload,
        &work,
        ScriptVariables::Refuse,
        check,
        &mut |session| {
            ensure!(
                observe_core_ids(session)? == identities && observe_year_offset(session)? == offset,
                "CF core relation identity or _YearOffset changed"
            );
            let actual = snapshot::read_session(session, database)?;
            let clock = observe_stage_clock(session)?;
            crate::file_infobase::verify_cf_stage_postimage(&source, &actual, &stage.rows, &clock)?;
            check_custody()
        },
    )?;
    Ok((stage, planned, before))
}

const CORE_TABLES: [&str; 7] = [
    "Config",
    "ConfigSave",
    "DBSchema",
    "Files",
    "Params",
    "SchemaStorage",
    "_YearOffset",
];
const CORE_OBJECT_SELECT: &str = "SELECT t.name COLLATE Latin1_General_100_BIN2, CONVERT(bigint,t.object_id) FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name COLLATE Latin1_General_100_BIN2=N'dbo' AND t.name COLLATE Latin1_General_100_BIN2 IN(N'Config',N'ConfigSave',N'DBSchema',N'Files',N'Params',N'SchemaStorage',N'_YearOffset') AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0";

// Ordinary native DDL is `_YearOffset (Offset int not null)`. This read-only
// member needs a trustworthy typed singleton and complete visible rows; an
// index or other harmless ordinary read layout does not constrain the value.
const YEAR_OFFSET_LAYOUT_GUARD_SQL: &str = r#"
DECLARE @cf_offset_id int=OBJECT_ID(N'dbo._YearOffset',N'U');
IF @cf_offset_id IS NULL
 OR EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id=@cf_offset_id)
 OR EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id=@cf_offset_id AND is_masked=1)
 OR (SELECT COUNT_BIG(*) FROM sys.columns WHERE object_id=@cf_offset_id)<>1
 OR NOT EXISTS(SELECT 1 FROM sys.columns WHERE object_id=@cf_offset_id AND column_id=1 AND name COLLATE Latin1_General_100_BIN2=N'Offset'
  AND TYPE_NAME(user_type_id)=N'int' AND system_type_id=user_type_id AND is_nullable=0 AND is_computed=0 AND is_identity=0
  AND is_sparse=0 AND is_column_set=0 AND is_hidden=0 AND is_filestream=0 AND is_rowguidcol=0 AND generated_always_type=0)
 THROW 57340,'CF stage requires visible ordinary _YearOffset layout',1;
"#;

const YEAR_OFFSET_SELECT: &str =
    "SELECT CONVERT(bigint,Offset) FROM dbo._YearOffset OPTION (EXPAND VIEWS)";
const STAGE_CLOCK_SELECT: &str = "SELECT CONVERT(varchar(33),Stamp,126) FROM #ibcmd_cf_clock";

fn observe_year_offset(session: &mut dyn crate::sql::SqlSession) -> Result<i32> {
    let mut offset = None;
    session.read_rows(YEAR_OFFSET_SELECT, &[], &mut |row| {
        ensure!(
            row.values.len() == 1 && offset.is_none(),
            "_YearOffset must contain exactly one value"
        );
        offset = Some(i32::try_from(row.i64(0)?)?);
        Ok(())
    })?;
    offset.context("_YearOffset has no value")
}

fn observe_stage_clock(
    session: &mut dyn crate::sql::SqlSession,
) -> Result<ibcmd_config_apply::snapshot::StoredTimestamp> {
    let mut stamp = None;
    session.read_rows(STAGE_CLOCK_SELECT, &[], &mut |mut row| {
        ensure!(
            row.values.len() == 1 && stamp.is_none(),
            "CF stage clock receipt differs"
        );
        stamp = Some(ibcmd_config_apply::snapshot::StoredTimestamp::SqlServer(
            row.take_text(0)?,
        ));
        Ok(())
    })?;
    stamp.context("CF stage clock receipt is missing")
}

fn capture_core_ids_sql() -> String {
    format!(
        "DECLARE @cf_core_ids TABLE(Name nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL PRIMARY KEY,Id bigint NOT NULL UNIQUE);\nINSERT INTO @cf_core_ids {CORE_OBJECT_SELECT};\nIF (SELECT COUNT_BIG(*) FROM @cf_core_ids)<>{} THROW 57340,'CF requires ordinary core relation identities',1;\n",
        CORE_TABLES.len()
    )
}
fn recheck_core_ids_sql() -> String {
    format!(
        "IF EXISTS(SELECT Name,Id FROM @cf_core_ids EXCEPT {CORE_OBJECT_SELECT}) OR EXISTS({CORE_OBJECT_SELECT} EXCEPT SELECT Name,Id FROM @cf_core_ids) THROW 57340,'CF core relation identity changed',1;\n"
    )
}
fn observe_core_ids(session: &mut dyn crate::sql::SqlSession) -> Result<BTreeMap<String, i64>> {
    let mut ids = BTreeMap::new();
    let mut seen = BTreeSet::new();
    session.read_rows(CORE_OBJECT_SELECT, &[], &mut |mut row| {
        ensure!(row.values.len() == 2, "incomplete CF core identity receipt");
        let name = row.take_text(0)?;
        let id = row.i64(1)?;
        ensure!(
            id > 0
                && CORE_TABLES.contains(&name.as_str())
                && seen.insert(id)
                && ids.insert(name, id).is_none(),
            "invalid CF core identity receipt"
        );
        Ok(())
    })?;
    ensure!(
        ids.len() == CORE_TABLES.len(),
        "incomplete CF core identity census"
    );
    Ok(ids)
}

#[cfg(test)]
#[path = "cf_load_stage/session_tests.rs"]
mod session_tests;

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::{Compression, write::DeflateEncoder};
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};

    use super::*;

    fn deflate(bytes: &[u8], level: Compression) -> Vec<u8> {
        let mut encoder = DeflateEncoder::new(Vec::new(), level);
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    /// The rows of a bcp native file of the bulk stage's table, part by part:
    /// `(FileName, Kind, DataSize, PartNo, BinaryData)`.
    fn read_bcp(bytes: &[u8]) -> Vec<(String, u8, i64, i32, Vec<u8>)> {
        let mut rows = Vec::new();
        let mut at = 0;
        let take = |at: &mut usize, len: usize| {
            let slice = &bytes[*at..*at + len];
            *at += len;
            slice
        };
        while at < bytes.len() {
            let name_len = u16::from_le_bytes(take(&mut at, 2).try_into().unwrap()) as usize;
            let units = take(&mut at, name_len)
                .chunks(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>();
            let kind = take(&mut at, 1)[0];
            let data_size = i64::from_le_bytes(take(&mut at, 8).try_into().unwrap());
            let part = i32::from_le_bytes(take(&mut at, 4).try_into().unwrap());
            let len = i64::from_le_bytes(take(&mut at, 8).try_into().unwrap()) as usize;
            let blob = take(&mut at, len).to_vec();
            rows.push((
                String::from_utf16(&units).unwrap(),
                kind,
                data_size,
                part,
                blob,
            ));
        }
        rows
    }

    fn scratch(tag: &str) -> crate::test_scratch::TestScratch {
        let dir = std::env::temp_dir().join(format!(
            "ibcmd-rs-cf-load-stage-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        crate::test_scratch::TestScratch::adopt(dir)
    }

    #[test]
    fn a_row_over_the_part_size_is_staged_in_parts_of_the_whole_size() {
        let dir = scratch("parts");
        // A body that does not compress: its stored stream is over the
        // platform's part size, so the table keeps it in two parts.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let noise = (0..CONFIG_ROW_PART_BYTES + 4096)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect::<Vec<_>>();
        let big = deflate(&noise, Compression::none());
        assert!(big.len() > CONFIG_ROW_PART_BYTES);
        let small = |text: &str| deflate(text.as_bytes(), Compression::default());
        let elements = [
            ("0a1b.0", big.clone()),
            ("root", small("{2,0a1b,}")),
            ("version", small("{{216,0}}")),
            ("versions", small("{1,1,\"\",0a1b}")),
        ];
        let document = Format15Document::new(
            4,
            elements
                .iter()
                .map(|(name, data)| Format15Element::named(name, Some(data.clone())))
                .collect(),
        );
        let cf = dir.join("big.cf");
        fs::write(&cf, write_format15_to_vec(&document).unwrap()).unwrap();

        let rows = cf_stage_rows(&cf).unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row.file_name.as_str())
                .collect::<Vec<_>>(),
            ["0a1b.0", "root", "version", "versions"]
        );
        let report = write_stage_scripts(&cf, &rows, "Db", &dir.join("load.sql")).unwrap();
        assert_eq!(
            (report.rows, report.parts, report.multi_part_rows),
            (4, 5, 1)
        );
        assert!(!report.carries_deleted_row && !report.written_to_database);

        let staged = read_bcp(&fs::read(&report.rows_file).unwrap());
        assert_eq!(staged.len(), 5);
        let (first, second) = (&staged[0], &staged[1]);
        assert_eq!((first.0.as_str(), first.3), ("0a1b.0", 0));
        assert_eq!((second.0.as_str(), second.3), ("0a1b.0", 1));
        assert_eq!(first.2, big.len() as i64);
        assert_eq!(second.2, big.len() as i64);
        assert_eq!(first.4.len(), CONFIG_ROW_PART_BYTES);
        assert_eq!([first.4.clone(), second.4.clone()].concat(), big);
        for (row, (name, data)) in staged[2..].iter().zip(&elements[1..]) {
            assert_eq!(
                (row.0.as_str(), row.1, row.2, row.3),
                (*name, 0, data.len() as i64, 0)
            );
            assert_eq!(&row.4, data);
        }
        let apply = fs::read_to_string(&report.scripts[1]).unwrap();
        assert!(apply.contains("USE [Db];"), "{apply}");
        assert!(apply.contains(") <> 5\n"), "{apply}");
        assert!(apply.contains("DELETE FROM dbo.ConfigSave;"), "{apply}");
    }

    #[test]
    fn a_file_that_is_no_configuration_or_is_damaged_is_refused() {
        let dir = scratch("refused");
        let cf = dir.join("extension.cfe");
        let document = Format15Document::new(
            1,
            vec![Format15Element::named(
                "configinfo",
                Some(deflate(b"{}", Compression::default())),
            )],
        );
        fs::write(&cf, write_format15_to_vec(&document).unwrap()).unwrap();
        let error = cf_stage_rows(&cf).unwrap_err().to_string();
        assert!(error.contains("`root`"), "{error}");

        let damaged = dir.join("damaged.cf");
        let document = Format15Document::new(
            3,
            ["root", "version", "versions"]
                .into_iter()
                .map(|name| {
                    Format15Element::named(
                        name,
                        Some(if name == "version" {
                            b"not deflate".to_vec()
                        } else {
                            deflate(b"{}", Compression::default())
                        }),
                    )
                })
                .collect(),
        );
        fs::write(&damaged, write_format15_to_vec(&document).unwrap()).unwrap();
        let error = cf_stage_rows(&damaged).unwrap_err().to_string();
        assert!(error.contains("element version"), "{error}");
    }

    #[test]
    fn ordinary_cf_source_checks_are_not_bounded_research_checks() {
        let dir = scratch("source-policy");
        let body = deflate(&vec![b' '; 2 * 1024 * 1024], Compression::default());
        let document = Format15Document::new(
            3,
            REQUIRED_ROWS
                .into_iter()
                .map(|name| Format15Element::named(name, Some(body.clone())))
                .collect(),
        );
        let path = dir.join("ratio.cf");
        fs::write(&path, write_format15_to_vec(&document).unwrap()).unwrap();
        assert!(
            cf_stage_rows(&path)
                .unwrap_err()
                .chain()
                .any(|cause| cause.to_string().contains("ratio"))
        );
        let rows = read_stage_rows(&path, SourceOperationPolicy::Source, &mut || Ok(())).unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.blob == body));
    }

    #[test]
    fn checked_complete_cf_load_is_interruptible_at_intake_conversion_and_finish() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.cf");
        let original = fs::read(&path).unwrap();
        let mut calls = 0;
        let rows = cf_load_rows_with_check(&path, &mut || {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert!(rows.len() >= REQUIRED_ROWS.len() && calls > rows.len());
        for fail_at in [1, calls / 2, calls] {
            let mut current = 0;
            let error = cf_load_rows_with_check(&path, &mut || {
                current += 1;
                if current == fail_at {
                    Err(StorageBuildError::Interrupted(
                        "controlled cancellation".into(),
                    ))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
            assert!(error.chain().any(|cause| matches!(
                cause.downcast_ref::<StorageBuildError>(),
                Some(StorageBuildError::Interrupted(_))
            )));
            assert_eq!(current, fail_at);
            assert_eq!(fs::read(&path).unwrap(), original);
        }
    }

    #[test]
    fn ordinary_cf_converted_inventory_survives_synthetic_mssql_bulk_storage() {
        use ibcmd_restructure::configuration_service::{
            inflate_complete_row, parse_versions_plain,
        };
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.cf");
        let original = fs::read(&path).unwrap();
        let archived = cf_stage_rows(&path).unwrap();
        let loaded = cf_load_rows(&path).unwrap();
        assert_eq!(archived.len(), loaded.len());
        for (a, b) in archived.iter().zip(&loaded) {
            assert_eq!(a.file_name, b.file_name);
            if a.file_name != VERSIONS {
                assert_eq!(a.blob, b.blob);
            }
        }
        let dir = scratch("converted-bulk");
        let report =
            write_stage_scripts(&path, &loaded, "Synthetic", &dir.join("load.sql")).unwrap();
        assert!(!report.written_to_database);
        let staged = read_bcp(&fs::read(report.rows_file).unwrap());
        assert_eq!(staged.len(), loaded.len());
        for (row, expected) in staged.iter().zip(&loaded) {
            assert_eq!(row.0, expected.file_name);
            assert_eq!(row.4, expected.blob);
            assert_eq!(row.2, i64::try_from(expected.blob.len()).unwrap());
            assert_eq!(row.3, 0);
        }
        let versions = staged.iter().find(|row| row.0 == VERSIONS).unwrap();
        let inventory = parse_versions_plain(&inflate_complete_row(&versions.4).unwrap()).unwrap();
        inventory
            .validate_exact_inventory(&staged.iter().map(|row| row.0.clone()).collect())
            .unwrap();
        assert_ne!(inventory.entries[VERSIONS], NIL_UUID);
        assert_eq!(cf_stage_rows(&path).unwrap(), archived);
        assert_eq!(fs::read(&path).unwrap(), original);
    }

    #[test]
    fn ordinary_native_archive_admission_covers_both_carrier_revisions_and_full_matrix() {
        use ibcmd_restructure::configuration_service::{
            inflate_complete_row, parse_versions_plain,
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for relative in [
            "external/config_compat/c10_e27/input.cf",
            "external/choice_list_dates/input.cf",
            "file-infobase/tiny.cf",
            "full-matrix/configuration.cf",
        ] {
            let input = root.join(relative);
            let rows = cf_load_rows(&input).unwrap_or_else(|error| panic!("{relative}: {error:#}"));
            let map = rows.iter().find(|row| row.file_name == VERSIONS).unwrap();
            let versions = parse_versions_plain(&inflate_complete_row(&map.blob).unwrap()).unwrap();
            versions
                .validate_exact_inventory(&rows.iter().map(|row| row.file_name.clone()).collect())
                .unwrap();
        }
    }
}
