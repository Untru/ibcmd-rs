//! Native main-configuration generation identity, without producing an export.
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use super::{EXIT_FAILED, parse::Common, read_requested_password, sql_server_name};
use crate::infobase::{ConnectionConfig, ConnectionRequest, PlatformNeed, resolve_connection};
use crate::mssql_dump::config_save::MssqlGenerationCounts;
use crate::sql::{
    Dbms, ScriptVariables, SqlClient, SqlExec, SqlOptions, SqlParam, SqlRow, SqlTarget,
    mssql::{TdsConnection, TdsPool, sql_row},
};

pub(super) fn run(mut common: Common) -> i32 {
    const COMMAND: &str = "infobase config generation-id";
    if common.user.is_some() || common.password.is_some() {
        eprintln!(
            "[WARN] Параметры --user и --password приняты для совместимости. Вход в информационную базу не проверяется."
        );
    }
    if let Err(error) = read_requested_password(&mut common) {
        eprintln!("[ERROR] {error}");
        crate::error_report::record_error(Some(COMMAND), &error);
        return EXIT_FAILED;
    }
    match read(&common) {
        Ok(value) => {
            // Windows native stdout has a literal LF followed by the console
            // terminator. The forty identifier digits are host-independent.
            if cfg!(windows) {
                print!("{value}\n\r\n");
            } else {
                print!("{value}\n\n");
            }
            0
        }
        Err(error) => {
            let message = format!("{error:#}");
            eprintln!("[ERROR] {message}");
            crate::error_report::record_error(Some(COMMAND), &message);
            EXIT_FAILED
        }
    }
}

fn read(common: &Common) -> Result<String> {
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
        "generation identity cannot use a research row override"
    );
    let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
    let config = resolve_connection(ConnectionRequest {
        settings: common.settings.as_deref(),
        native_config: common.native_config.as_deref(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.as_deref(),
        dbms: common.dbms.as_deref(),
        db_server: common.db_server.as_deref(),
        db_name: common.db_name.as_deref(),
        db_user: common.db_user.as_deref(),
        db_pwd: common.db_pwd.as_deref(),
        db_pwd_env: password_env,
        need: PlatformNeed::Given,
    })?;
    let postgres = config.postgres()?;
    if config.file_infobase.is_some() || postgres.is_some() {
        let sql =
            SqlExec::detached("generation identity from selected local File/PostgreSQL reader");
        return crate::mssql_dump::config_save::read_generation_id(
            &sql,
            &config.db_name,
            config.file_infobase.as_deref(),
            postgres.as_ref(),
        );
    }
    with_mssql_reader(common, &config, |sql, counts| {
        crate::mssql_dump::config_save::read_mssql_generation_id(sql, &config.db_name, counts)
    })
}

/// Reuse the same dedicated local metadata-only transaction and checked
/// physical table count receipts for the declaration inventory.
pub(super) fn with_mssql_reader<T>(
    common: &Common,
    config: &ConnectionConfig,
    read: impl FnOnce(&SqlExec, MssqlGenerationCounts) -> Result<T>,
) -> Result<T> {
    with_mssql_pair_reader(common, config, MetadataPair::Main, read)
}

pub(super) fn with_mssql_registry_reader<T>(
    common: &Common,
    config: &ConnectionConfig,
    read: impl FnOnce(&SqlExec, u64, u64) -> Result<T>,
) -> Result<T> {
    with_mssql_pair_reader(
        common,
        config,
        MetadataPair::ExtensionRegistry,
        |sql, counts| read(sql, counts.config, counts.configsave),
    )
}

#[derive(Clone, Copy)]
enum MetadataPair {
    Main,
    ExtensionRegistry,
    ActiveExtension,
    ActiveExtensionUpdate,
    ExtensionStage,
}

impl MetadataPair {
    fn tables(self) -> &'static [&'static str] {
        match self {
            Self::Main => &["Config", "ConfigSave"],
            Self::ExtensionRegistry => &["_ExtensionsInfo", "_ExtensionsInfoNGS"],
            Self::ActiveExtension => {
                ibcmd_schema::extension_registry::SqlExtensionStorageLayout::MSSQL_ACTIVE_RELATIONS
            }
            Self::ActiveExtensionUpdate => {
                ibcmd_schema::extension_registry::SqlExtensionStorageLayout::MSSQL_PROPERTY_UPDATE_RELATIONS
            }
            Self::ExtensionStage => {
                ibcmd_schema::extension_registry::SqlExtensionStorageLayout::MSSQL_STAGE_RELATIONS
            }
        }
    }

    fn admission(self) -> String {
        match self {
            Self::Main => ADMISSION.to_owned(),
            Self::ExtensionRegistry => REGISTRY_ADMISSION.to_owned(),
            Self::ActiveExtension | Self::ActiveExtensionUpdate | Self::ExtensionStage => {
                // Only the fixed ordinary relation roles above enter the
                // catalog predicate. No input identifier or setting is changed.
                let tables = self.tables();
                let names = tables
                    .iter()
                    .map(|name| format!("N'{name}'"))
                    .collect::<Vec<_>>()
                    .join(",");
                let columns=tables.iter().map(|name|format!("(SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name=N'{name}' AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0 AND t.is_filetable=0)")).collect::<Vec<_>>().join(",");
                format!(
                    "SELECT CONVERT(bigint,CASE WHEN DB_ID()=DB_ID(@P1) THEN 1 ELSE 0 END),CONVERT(bigint,CASE WHEN ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)=1 AND (NOT EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') OR ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)=1) THEN 1 ELSE 0 END),{columns},(SELECT COUNT_BIG(*) FROM sys.security_predicates p JOIN sys.tables t ON t.object_id=p.target_object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN({names})),(SELECT COUNT_BIG(*) FROM sys.masked_columns m JOIN sys.tables t ON t.object_id=m.object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN({names}) AND m.is_masked=1)"
                )
            }
        }
    }
}

fn with_mssql_pair_reader<T>(
    common: &Common,
    config: &ConnectionConfig,
    pair: MetadataPair,
    read: impl FnOnce(&SqlExec, MssqlGenerationCounts) -> Result<T>,
) -> Result<T> {
    with_mssql_scope_reader(common, config, pair, |sql, counts| {
        let tables = pair.tables();
        read(
            sql,
            MssqlGenerationCounts {
                config: counts[tables[0]],
                configsave: counts[tables[1]],
            },
        )
    })
}

pub(super) fn with_mssql_active_extension_reader<T>(
    common: &Common,
    config: &ConnectionConfig,
    read: impl FnOnce(&SqlExec, &BTreeMap<&'static str, u64>) -> Result<T>,
) -> Result<T> {
    with_mssql_scope_reader(common, config, MetadataPair::ActiveExtension, read)
}

pub(super) fn with_mssql_extension_stage_reader<T>(
    common: &Common,
    config: &ConnectionConfig,
    read: impl FnOnce(&SqlExec, &BTreeMap<&'static str, u64>) -> Result<T>,
) -> Result<T> {
    with_mssql_scope_reader(common, config, MetadataPair::ExtensionStage, read)
}

/// Fixed ordinary storage admission reused for the independent stage writer.
pub(super) fn mssql_extension_stage_admission() -> String {
    MetadataPair::ExtensionStage.admission()
}

fn scope_reader_sql(common: &Common, config: &ConnectionConfig) -> Result<SqlExec> {
    let server = sql_server_name(&config.db_server);
    SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env: common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
        trust_server_certificate: common.trust_server_certificate
            || config.trust_server_certificate,
    })
}

fn with_mssql_scope_reader<T>(
    common: &Common,
    config: &ConnectionConfig,
    pair: MetadataPair,
    read: impl FnOnce(&SqlExec, &BTreeMap<&'static str, u64>) -> Result<T>,
) -> Result<T> {
    ensure!(
        config.dbms.eq_ignore_ascii_case("MSSQLServer"),
        "unsupported local main metadata backend"
    );
    let sql = scope_reader_sql(common, config)?;
    let mut target = sql.target().clone();
    // Bind the dedicated session's catalog to the selected database.
    target.database = Some(config.db_name.clone());
    let connection = TdsPool::new(target.clone(), 1)?.dedicated()?;
    held_read_scope(target, connection, &config.db_name, pair, read)
}

// Existing TDS connection, not a new transport. This internal adapter
// permits the shared inventory/payload reader to use one owned session
// without changing the other pooled MSSQL read/export routes.
trait Session: Send + 'static {
    fn batch(&mut self, statement: &str) -> Result<()>;
    fn rows(
        &mut self,
        statement: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()>;
}

impl Session for TdsConnection {
    fn batch(&mut self, statement: &str) -> Result<()> {
        self.run_batch(statement)
    }
    fn rows(
        &mut self,
        statement: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        self.query_each(statement, params, |row| each(sql_row(row)))
    }
}

struct HeldReader<S>(Arc<Mutex<S>>);

impl<S: Session> SqlClient for HeldReader<S> {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, _: &str, _: ScriptVariables) -> Result<()> {
        bail!("generation identity session cannot write")
    }
    fn execute(&self, _: &str, _: &[SqlParam<'_>]) -> Result<u64> {
        bail!("generation identity session cannot write")
    }
    fn write_rows(&self, _: &str, _: &[&str], _: &[Vec<SqlParam<'_>>]) -> Result<u64> {
        bail!("generation identity session cannot write")
    }
    fn query_json(&self, _: &str) -> Result<Option<String>> {
        bail!("unexpected generation identity query")
    }
    fn read_rows(
        &self,
        statement: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        let mut connection = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("generation read session lost"))?;
        require_state(&mut *connection, (1, 1))?;
        connection.rows(statement, params, each)?;
        require_state(&mut *connection, (1, 1))
    }
}

// Capture the caller's state before SELECT, which can see its own
// autocommit transaction (SQL Server 17.0.1155.3, #817).
const STATUS: &str = "DECLARE @ibcmd_trancount int=@@TRANCOUNT,@ibcmd_xact_state int=XACT_STATE(); SELECT @ibcmd_trancount,@ibcmd_xact_state";
const BEGIN: &str =
    "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; SET LOCK_TIMEOUT 0; BEGIN TRANSACTION;";
const ROLLBACK: &str = "ROLLBACK TRANSACTION;";
// The same normal metadata visibility rule as #872: do not infer absence
// of a security predicate or masked column when the login cannot see the
// database's storage definitions. In particular, accepting a complete row
// count is insufficient when the returned column values can be masked.
// No authorization or server setting is changed.
const ADMISSION: &str = "SELECT
 CONVERT(bigint,CASE WHEN DB_ID()=DB_ID(@P1) THEN 1 ELSE 0 END),
 CONVERT(bigint,CASE WHEN ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)=1 AND (NOT EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') OR ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)=1) THEN 1 ELSE 0 END),
 (SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name=N'Config' AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0),
 (SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name=N'ConfigSave' AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0),
 (SELECT COUNT_BIG(*) FROM sys.security_predicates p JOIN sys.tables t ON t.object_id=p.target_object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN(N'Config',N'ConfigSave')),
 (SELECT COUNT_BIG(*) FROM sys.masked_columns m JOIN sys.tables t ON t.object_id=m.object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN(N'Config',N'ConfigSave') AND m.is_masked=1)";

// The registry pair uses the same ordinary relation and visibility check;
// the two exact table names are fixed roles, not caller-controlled input.
const REGISTRY_ADMISSION: &str = "SELECT
 CONVERT(bigint,CASE WHEN DB_ID()=DB_ID(@P1) THEN 1 ELSE 0 END),
 CONVERT(bigint,CASE WHEN ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)=1 AND (NOT EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') OR ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)=1) THEN 1 ELSE 0 END),
 (SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name=N'_ExtensionsInfo' AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0 AND t.is_filetable=0),
 (SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name=N'_ExtensionsInfoNGS' AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0 AND t.is_filetable=0),
 (SELECT COUNT_BIG(*) FROM sys.security_predicates p JOIN sys.tables t ON t.object_id=p.target_object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN(N'_ExtensionsInfo',N'_ExtensionsInfoNGS')),
 (SELECT COUNT_BIG(*) FROM sys.masked_columns m JOIN sys.tables t ON t.object_id=m.object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN(N'_ExtensionsInfo',N'_ExtensionsInfoNGS') AND m.is_masked=1)";

fn state(connection: &mut impl Session) -> Result<(i64, i64)> {
    let mut value = None;
    connection.rows(STATUS, &[], &mut |row| {
        ensure!(
            row.values.len() == 2 && value.is_none(),
            "invalid MSSQL read transaction receipt"
        );
        value = Some((row.i64(0)?, row.i64(1)?));
        Ok(())
    })?;
    value.context("missing MSSQL read transaction receipt")
}

fn require_state(connection: &mut impl Session, expected: (i64, i64)) -> Result<()> {
    ensure!(
        state(connection)? == expected,
        "MSSQL generation read transaction is not in its expected state"
    );
    Ok(())
}

fn lock_table(connection: &mut impl Session, database: &str, table: &str) -> Result<u64> {
    // A shared table lock under HOLDLOCK/serializable survives until the
    // owner's rollback. COUNT_BIG supplies one complete receipt even for an
    // empty table. No database or server configuration is changed.
    let statement = lock_statement(database, table, false);
    let mut count = None;
    connection.rows(&statement, &[], &mut |row| {
        ensure!(
            row.values.len() == 1 && count.is_none(),
            "invalid MSSQL configuration lock receipt"
        );
        count = Some(row.i64(0)?);
        Ok(())
    })?;
    let count = u64::try_from(count.context("missing MSSQL configuration lock receipt")?)
        .context("negative MSSQL configuration lock count")?;
    require_state(connection, (1, 1))?;
    Ok(count)
}

fn lock_statement(database: &str, table: &str, exclusive: bool) -> String {
    let database = database.replace(']', "]]");
    let lock = if exclusive { "TABLOCKX" } else { "TABLOCK" };
    format!(
        "SELECT COUNT_BIG(*) FROM [{database}].dbo.[{table}] WITH ({lock},HOLDLOCK) OPTION (EXPAND VIEWS)"
    )
}

fn catalog_row(row: SqlRow, count: usize, observed: &mut Option<Vec<i64>>) -> Result<()> {
    ensure!(
        row.values.len() == count + 4 && observed.is_none(),
        "invalid MSSQL configuration catalog receipt"
    );
    ensure!(
        row.i64(0)? == 1 && row.i64(1)? == 1,
        "MSSQL generation identity requires visible storage definitions in the selected database"
    );
    let mut ids = Vec::new();
    ids.try_reserve_exact(count)?;
    for index in 0..count {
        let id = row
            .i64(index + 2)
            .context("missing ordinary metadata relation")?;
        ensure!(
            id > 0 && !ids.contains(&id),
            "unclassified MSSQL metadata relation identities"
        );
        ids.push(id);
    }
    ensure!(
        row.i64(count + 2)? == 0,
        "MSSQL generation identity cannot prove complete unfiltered storage visibility"
    );
    ensure!(
        row.i64(count + 3)? == 0,
        "MSSQL generation identity cannot prove complete unmasked storage visibility"
    );
    *observed = Some(ids);
    Ok(())
}

fn admitted_tables(
    connection: &mut impl Session,
    database: &str,
    pair: MetadataPair,
) -> Result<Vec<i64>> {
    let mut observed = None;
    let count = pair.tables().len();
    connection.rows(&pair.admission(), &[SqlParam::Text(database)], &mut |row| {
        catalog_row(row, count, &mut observed)
    })?;
    require_state(connection, (1, 1))?;
    observed.context("missing MSSQL configuration catalog receipt")
}

/// Reuse the active CFE read relation/visibility proof in the dedicated
/// precommit writer, with an exclusive lock on its sole mutable relation.
pub(super) fn protect_mssql_extension_write(
    session: &mut dyn crate::sql::SqlSession,
    database: &str,
) -> Result<BTreeMap<&'static str, u64>> {
    protect_mssql_extension_mutation(session, database, false)
}

pub(super) fn protect_mssql_extension_activation(
    session: &mut dyn crate::sql::SqlSession,
    database: &str,
) -> Result<BTreeMap<&'static str, u64>> {
    protect_mssql_extension_mutation(session, database, true)
}

fn protect_mssql_extension_mutation(
    session: &mut dyn crate::sql::SqlSession,
    database: &str,
    activation: bool,
) -> Result<BTreeMap<&'static str, u64>> {
    let pair = MetadataPair::ActiveExtensionUpdate;
    let require_active = |session: &mut dyn crate::sql::SqlSession| -> Result<()> {
        let rows = session.query_rows(STATUS, &[])?;
        ensure!(
            rows.len() == 1
                && rows[0].values.len() == 2
                && rows[0].i64(0)? == 1
                && rows[0].i64(1)? == 1,
            "MSSQL extension update lost its held transaction"
        );
        Ok(())
    };
    let admit = |session: &mut dyn crate::sql::SqlSession| -> Result<Vec<i64>> {
        let mut observed = None;
        session.read_rows(&pair.admission(), &[SqlParam::Text(database)], &mut |row| {
            catalog_row(row, pair.tables().len(), &mut observed)
        })?;
        require_active(session)?;
        observed.context("missing MSSQL extension update catalog receipt")
    };
    let before = admit(session)?;
    let mut counts = BTreeMap::new();
    for &table in pair.tables() {
        crate::cancel::check()?;
        let rows = session.query_rows(
            &lock_statement(
                database,
                table,
                table == "_ExtensionsInfo"
                    || (activation && matches!(table, "ConfigCAS" | "ConfigCASSave")),
            ),
            &[],
        )?;
        ensure!(
            rows.len() == 1 && rows[0].values.len() == 1,
            "invalid MSSQL extension update lock receipt"
        );
        counts.insert(table, u64::try_from(rows[0].i64(0)?)?);
        require_active(session)?;
    }
    ensure!(
        admit(session)? == before,
        "MSSQL extension relation identity changed before held lock"
    );
    let triggers=session.query_rows("SELECT COUNT_BIG(*) FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo._ExtensionsInfo',N'U') AND is_disabled=0",&[])?;
    ensure!(
        triggers.len() == 1 && triggers[0].values.len() == 1 && triggers[0].i64(0)? == 0,
        "unclassified SQL Server extension registry trigger"
    );
    // An indexed view or cascading relationship would make the sole-row
    // mutation affect state beyond the measured ordinary registry.
    let dependencies=session.query_rows("SELECT COUNT_BIG(*) FROM sys.foreign_keys WHERE (parent_object_id=OBJECT_ID(N'dbo._ExtensionsInfo',N'U') OR referenced_object_id=OBJECT_ID(N'dbo._ExtensionsInfo',N'U')) AND is_disabled=0",&[])?;
    ensure!(
        dependencies.len() == 1
            && dependencies[0].values.len() == 1
            && dependencies[0].i64(0)? == 0,
        "unclassified SQL Server extension registry relation dependency"
    );
    let views = session.query_rows(
        "SELECT COUNT_BIG(*) FROM sys.sql_expression_dependencies d JOIN sys.views v ON v.object_id=d.referencing_id JOIN sys.indexes i ON i.object_id=v.object_id AND i.index_id>0 WHERE d.referenced_id=OBJECT_ID(N'dbo._ExtensionsInfo',N'U')",
        &[],
    )?;
    ensure!(
        views.len() == 1 && views[0].values.len() == 1 && views[0].i64(0)? == 0,
        "unclassified indexed view of SQL Server extension registry"
    );
    if activation {
        let views = session.query_rows(
            "SELECT COUNT_BIG(*) FROM sys.sql_expression_dependencies d JOIN sys.views v ON v.object_id=d.referencing_id JOIN sys.indexes i ON i.object_id=v.object_id AND i.index_id>0 WHERE d.referenced_id IN (OBJECT_ID(N'dbo.ConfigCAS',N'U'),OBJECT_ID(N'dbo.ConfigCASSave',N'U'))",
            &[],
        )?;
        ensure!(
            views.len() == 1 && views[0].values.len() == 1 && views[0].i64(0)? == 0,
            "unclassified indexed view of SQL Server extension content"
        );
    }
    require_active(session)?;
    Ok(counts)
}

#[cfg(test)]
fn held_read<S: Session, T>(
    target: SqlTarget,
    session: S,
    database: &str,
    read: impl FnOnce(&SqlExec, MssqlGenerationCounts) -> Result<T>,
) -> Result<T> {
    held_read_pair(target, session, database, MetadataPair::Main, read)
}

#[cfg(test)]
fn held_read_pair<S: Session, T>(
    target: SqlTarget,
    session: S,
    database: &str,
    pair: MetadataPair,
    read: impl FnOnce(&SqlExec, MssqlGenerationCounts) -> Result<T>,
) -> Result<T> {
    held_read_scope(target, session, database, pair, |sql, counts| {
        let tables = pair.tables();
        read(
            sql,
            MssqlGenerationCounts {
                config: counts[tables[0]],
                configsave: counts[tables[1]],
            },
        )
    })
}

fn held_read_scope<S: Session, T>(
    target: SqlTarget,
    session: S,
    database: &str,
    pair: MetadataPair,
    read: impl FnOnce(&SqlExec, &BTreeMap<&'static str, u64>) -> Result<T>,
) -> Result<T> {
    ensure!(
        !database.is_empty() && !database.contains('\0'),
        "invalid MSSQL generation database name"
    );
    let shared = Arc::new(Mutex::new(session));
    let mut started = false;
    let result = (|| {
        let counts = {
            let mut session = shared
                .lock()
                .map_err(|_| anyhow::anyhow!("generation read session lost"))?;
            require_state(&mut *session, (0, 0))?;
            started = true;
            session.batch(BEGIN)?;
            require_state(&mut *session, (1, 1))?;
            let admitted = admitted_tables(&mut *session, database, pair)?;
            let mut counts = BTreeMap::new();
            for &table in pair.tables() {
                counts.insert(table, lock_table(&mut *session, database, table)?);
            }
            ensure!(
                admitted_tables(&mut *session, database, pair)? == admitted,
                "MSSQL configuration relations changed before held generation read"
            );
            counts
        };
        let sql = SqlExec::with_client(target, Box::new(HeldReader(Arc::clone(&shared))));
        let result = read(&sql, &counts)?;
        drop(sql);
        crate::cancel::check()?;
        let mut session = shared
            .lock()
            .map_err(|_| anyhow::anyhow!("generation read session lost"))?;
        require_state(&mut *session, (1, 1))?;
        Ok(result)
    })();
    // The session is dedicated: any undrained error/panic drops its socket
    // and releases the read locks. No result may escape without confirmed
    // rollback and an idle receipt.
    let cleanup = if started {
        (|| {
            let mut session = shared
                .lock()
                .map_err(|_| anyhow::anyhow!("generation read session lost"))?;
            let current = state(&mut *session)?;
            if current == (0, 0) {
                ensure!(
                    result.is_err(),
                    "MSSQL generation read transaction ended before rollback"
                );
                return Ok(());
            }
            ensure!(
                matches!(current, (1, 1) | (1, -1)),
                "MSSQL generation read ownership became ambiguous"
            );
            session.batch(ROLLBACK)?;
            require_state(&mut *session, (0, 0))
        })()
    } else {
        Ok(())
    };
    match (result, cleanup) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => {
            Err(error.context("MSSQL generation read rollback was not confirmed"))
        }
        (Err(error), Err(cleanup)) => Err(error.context(format!(
            "MSSQL generation read rollback not confirmed: {cleanup:#}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::{SqlBackend, SqlLogin, SqlValue};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Receipt {
        Complete,
        BeginIdle,
        Filtered,
        Masked,
        MaskedAfterLock,
        MissingMaskCount,
        InvalidMaskCount,
        NullMaskCount,
        UnknownVisibility,
        AbsentTable,
        ExternalTable,
        RemoteArchiveTable,
        MissingCatalog,
        ChangedCatalog,
        MissingLock,
        LostRead,
        UnconfirmedRollback,
    }

    struct Synthetic {
        receipt: Receipt,
        tx: (i64, i64),
        admission_calls: usize,
        log: Arc<Mutex<Vec<String>>>,
    }

    impl Synthetic {
        fn append_mask_count(&self, statement: &str, values: &mut Vec<SqlValue>) {
            if !statement.contains("sys.masked_columns")
                || self.receipt == Receipt::MissingMaskCount
            {
                return;
            }
            values.push(match self.receipt {
                Receipt::InvalidMaskCount => SqlValue::Int(-1),
                Receipt::NullMaskCount => SqlValue::Null,
                Receipt::Masked => SqlValue::Int(1),
                Receipt::MaskedAfterLock if self.admission_calls > 1 => SqlValue::Int(1),
                _ => SqlValue::Int(0),
            });
        }
    }

    impl Session for Synthetic {
        fn batch(&mut self, statement: &str) -> Result<()> {
            self.log.lock().unwrap().push(statement.into());
            match statement {
                BEGIN => {
                    if self.receipt != Receipt::BeginIdle {
                        self.tx = (1, 1);
                    }
                }
                ROLLBACK => {
                    if self.receipt != Receipt::UnconfirmedRollback {
                        self.tx = (0, 0);
                    }
                }
                _ => bail!("unexpected batch"),
            }
            Ok(())
        }
        fn rows(
            &mut self,
            statement: &str,
            params: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            self.log.lock().unwrap().push(statement.into());
            let values = if statement == STATUS {
                // SQL Server 17 can report XACT_STATE()=1 for the SELECT
                // statement itself, even when the caller has no transaction.
                // A receipt must capture both values before issuing SELECT.
                let captured = statement.split_once(';').is_some_and(|(capture, select)| {
                    capture.starts_with("DECLARE ")
                        && capture.contains("int=@@TRANCOUNT")
                        && capture.contains("int=XACT_STATE()")
                        && select.trim_start().starts_with("SELECT @")
                        && !select.contains("XACT_STATE()")
                });
                let xact = if self.tx == (0, 0) && !captured {
                    1
                } else {
                    self.tx.1
                };
                vec![SqlValue::Int(self.tx.0), SqlValue::Int(xact)]
            } else if statement == ADMISSION || statement == REGISTRY_ADMISSION {
                assert!(matches!(params, [SqlParam::Text("fixture]db")]));
                self.admission_calls += 1;
                if self.receipt == Receipt::MissingCatalog {
                    return Ok(());
                }
                let mut values = vec![
                    SqlValue::Int(1),
                    SqlValue::Int(1),
                    SqlValue::Int(10),
                    SqlValue::Int(11),
                    SqlValue::Int(0),
                ];
                match self.receipt {
                    Receipt::Filtered => values[4] = SqlValue::Int(1),
                    Receipt::UnknownVisibility => values[1] = SqlValue::Int(0),
                    Receipt::AbsentTable => values[3] = SqlValue::Null,
                    Receipt::ExternalTable => {
                        assert_eq!(statement.matches("t.is_external=0").count(), 2);
                        values[2] = SqlValue::Null;
                    }
                    Receipt::RemoteArchiveTable => {
                        assert_eq!(
                            statement
                                .matches("t.is_remote_data_archive_enabled=0")
                                .count(),
                            2
                        );
                        values[3] = SqlValue::Null;
                    }
                    Receipt::ChangedCatalog if self.admission_calls > 1 => {
                        values[3] = SqlValue::Int(12)
                    }
                    _ => {}
                }
                self.append_mask_count(statement, &mut values);
                values
            } else if statement == MetadataPair::ActiveExtension.admission() {
                assert!(matches!(params, [SqlParam::Text("fixture]db")]));
                self.admission_calls += 1;
                let names = MetadataPair::ActiveExtension.tables();
                if self.receipt == Receipt::MissingCatalog {
                    return Ok(());
                }
                assert_eq!(statement.matches("t.is_external=0").count(), names.len());
                assert_eq!(
                    statement
                        .matches("t.is_remote_data_archive_enabled=0")
                        .count(),
                    names.len()
                );
                let mut values = vec![
                    SqlValue::Int(1),
                    SqlValue::Int(i64::from(self.receipt != Receipt::UnknownVisibility)),
                ];
                values.extend((0..names.len()).map(|index| SqlValue::Int(10 + index as i64)));
                values.push(SqlValue::Int(i64::from(self.receipt == Receipt::Filtered)));
                self.append_mask_count(statement, &mut values);
                if matches!(
                    self.receipt,
                    Receipt::AbsentTable | Receipt::ExternalTable | Receipt::RemoteArchiveTable
                ) {
                    values[4] = SqlValue::Null;
                }
                if self.receipt == Receipt::ChangedCatalog && self.admission_calls > 1 {
                    values[4] = SqlValue::Int(500);
                }
                values
            } else if statement.contains("COUNT_BIG(*)") {
                if self.receipt == Receipt::MissingLock {
                    return Ok(());
                }
                assert!(statement.contains("OPTION (EXPAND VIEWS)"));
                vec![SqlValue::Int(
                    if statement.contains("[ConfigSave]")
                        || statement.contains("[_ExtensionsInfoNGS]")
                    {
                        3
                    } else {
                        17
                    },
                )]
            } else if statement == "SELECT synthetic" {
                if self.receipt == Receipt::LostRead {
                    self.tx = (0, 0);
                }
                vec![SqlValue::Int(42)]
            } else {
                bail!("unexpected read")
            };
            each(SqlRow {
                result_set: 0,
                values,
            })
        }
    }

    #[test]
    fn held_mssql_metadata_rejects_masked_columns_before_payload() {
        for pair in [
            MetadataPair::Main,
            MetadataPair::ExtensionRegistry,
            MetadataPair::ActiveExtension,
        ] {
            for receipt in [
                Receipt::Masked,
                Receipt::MaskedAfterLock,
                Receipt::MissingMaskCount,
                Receipt::InvalidMaskCount,
                Receipt::NullMaskCount,
            ] {
                let log = Arc::new(Mutex::new(Vec::new()));
                let session = Synthetic {
                    receipt,
                    tx: (0, 0),
                    admission_calls: 0,
                    log: Arc::clone(&log),
                };
                let target = SqlTarget {
                    server: "synthetic".into(),
                    database: None,
                    login: SqlLogin::Integrated,
                    trust_server_certificate: false,
                };
                let result = held_read_scope(target, session, "fixture]db", pair, |sql, _| {
                    Ok(sql.client().unwrap().query_rows("SELECT synthetic", &[])?[0].i64(0)?)
                });
                let log = log.lock().unwrap();
                assert!(
                    result.is_err(),
                    "masked storage admitted: {:?}",
                    pair.tables()
                );
                assert!(!log.iter().any(|query| query == "SELECT synthetic"));
                assert!(log.iter().any(|query| query == ROLLBACK));
                assert_eq!(
                    log.iter().any(|query| query.contains("TABLOCK,HOLDLOCK")),
                    receipt == Receipt::MaskedAfterLock
                );
            }
        }
    }

    #[test]
    fn held_mssql_metadata_mask_census_covers_exactly_each_held_scope() {
        for pair in [
            MetadataPair::Main,
            MetadataPair::ExtensionRegistry,
            MetadataPair::ActiveExtension,
        ] {
            let query = pair.admission();
            let names = pair
                .tables()
                .iter()
                .map(|name| format!("N'{name}'"))
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(query.matches("sys.masked_columns").count(), 1);
            assert!(query.contains(&format!(
                "(SELECT COUNT_BIG(*) FROM sys.masked_columns m JOIN sys.tables t ON t.object_id=m.object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN({names}) AND m.is_masked=1)"
            )));
            assert!(query.contains(&format!(
                "(SELECT COUNT_BIG(*) FROM sys.security_predicates p JOIN sys.tables t ON t.object_id=p.target_object_id JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN({names}))"
            )));
            assert!(query.contains(
                "ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)=1"
            ));
            assert!(query.contains("NOT EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') OR ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)=1"));
        }
    }

    #[test]
    fn generation_id_mssql_owns_both_tables_and_requires_rollback_receipt() {
        for receipt in [
            Receipt::Complete,
            Receipt::BeginIdle,
            Receipt::Filtered,
            Receipt::UnknownVisibility,
            Receipt::AbsentTable,
            Receipt::ExternalTable,
            Receipt::RemoteArchiveTable,
            Receipt::MissingCatalog,
            Receipt::ChangedCatalog,
            Receipt::MissingLock,
            Receipt::LostRead,
            Receipt::UnconfirmedRollback,
        ] {
            let log = Arc::new(Mutex::new(Vec::new()));
            let session = Synthetic {
                receipt,
                tx: (0, 0),
                admission_calls: 0,
                log: Arc::clone(&log),
            };
            let target = SqlTarget {
                server: "synthetic".into(),
                database: None,
                login: SqlLogin::Integrated,
                trust_server_certificate: false,
            };
            let result = held_read(target, session, "fixture]db", |sql, counts| {
                assert_eq!(
                    counts,
                    MssqlGenerationCounts {
                        config: 17,
                        configsave: 3
                    }
                );
                let SqlBackend::Client(client) = sql.backend() else {
                    unreachable!()
                };
                ensure!(
                    client.execute("unused", &[]).is_err(),
                    "read session admitted a write"
                );
                Ok(client.query_rows("SELECT synthetic", &[])?[0].i64(0)?)
            });
            let log = log.lock().unwrap();
            if receipt == Receipt::Complete {
                assert_eq!(result.unwrap(), 42);
                let lock_config = log
                    .iter()
                    .position(|line| {
                        line.contains("[fixture]]db].dbo.[Config] WITH (TABLOCK,HOLDLOCK)")
                    })
                    .unwrap();
                let lock_save = log
                    .iter()
                    .position(|line| {
                        line.contains("[fixture]]db].dbo.[ConfigSave] WITH (TABLOCK,HOLDLOCK)")
                    })
                    .unwrap();
                let read = log
                    .iter()
                    .position(|line| line == "SELECT synthetic")
                    .unwrap();
                let rollback = log.iter().position(|line| line == ROLLBACK).unwrap();
                let catalogs: Vec<_> = log
                    .iter()
                    .enumerate()
                    .filter_map(|(index, line)| (line == ADMISSION).then_some(index))
                    .collect();
                assert_eq!(catalogs.len(), 2);
                assert!(
                    catalogs[0] < lock_config
                        && lock_config < lock_save
                        && lock_save < catalogs[1]
                        && catalogs[1] < read
                        && read < rollback
                );
                assert_eq!(log.last().unwrap(), STATUS);
            } else {
                assert!(result.is_err());
                if !matches!(receipt, Receipt::LostRead | Receipt::UnconfirmedRollback) {
                    assert!(!log.iter().any(|line| line == "SELECT synthetic"));
                }
                if matches!(
                    receipt,
                    Receipt::Filtered
                        | Receipt::UnknownVisibility
                        | Receipt::AbsentTable
                        | Receipt::ExternalTable
                        | Receipt::RemoteArchiveTable
                        | Receipt::MissingCatalog
                ) {
                    assert!(!log.iter().any(|line| line.contains("TABLOCK,HOLDLOCK")));
                    assert!(log.iter().any(|line| line == ROLLBACK));
                }
            }
        }
    }

    #[test]
    fn generation_id_mssql_admits_only_local_ordinary_relations() {
        assert_eq!(
            ADMISSION.matches("t.is_external=0").count(),
            2,
            "external relation not excluded in both table proofs"
        );
        assert_eq!(
            ADMISSION
                .matches("t.is_remote_data_archive_enabled=0")
                .count(),
            2,
            "remote archive relation not excluded in both table proofs"
        );
    }

    #[test]
    fn extension_registry_mssql_holds_exact_registry_pair_and_refuses_filtered_or_replaced_tables()
    {
        for receipt in [
            Receipt::Complete,
            Receipt::Filtered,
            Receipt::ChangedCatalog,
            Receipt::UnconfirmedRollback,
        ] {
            let log = Arc::new(Mutex::new(Vec::new()));
            let session = Synthetic {
                receipt,
                tx: (0, 0),
                admission_calls: 0,
                log: Arc::clone(&log),
            };
            let target = SqlTarget {
                server: "synthetic".into(),
                database: None,
                login: SqlLogin::Integrated,
                trust_server_certificate: false,
            };
            let result = held_read_pair(
                target,
                session,
                "fixture]db",
                MetadataPair::ExtensionRegistry,
                |sql, counts| {
                    assert_eq!(
                        counts,
                        MssqlGenerationCounts {
                            config: 17,
                            configsave: 3
                        }
                    );
                    Ok(sql.client().unwrap().query_rows("SELECT synthetic", &[])?[0].i64(0)?)
                },
            );
            let log = log.lock().unwrap();
            assert!(
                log.iter()
                    .all(|statement| !statement.contains(".dbo.[Config]"))
            );
            assert!(REGISTRY_ADMISSION.contains("VIEW SECURITY DEFINITION"));
            if receipt == Receipt::Complete {
                assert_eq!(result.unwrap(), 42);
                assert_eq!(
                    log.iter()
                        .filter(|statement| statement.as_str() == REGISTRY_ADMISSION)
                        .count(),
                    2
                );
                assert!(log.iter().any(|statement| {
                    statement.contains(".dbo.[_ExtensionsInfo] WITH (TABLOCK,HOLDLOCK)")
                }));
                assert!(log.iter().any(|statement| {
                    statement.contains(".dbo.[_ExtensionsInfoNGS] WITH (TABLOCK,HOLDLOCK)")
                }));
            } else {
                assert!(result.is_err());
                if receipt == Receipt::Filtered {
                    assert!(
                        !log.iter()
                            .any(|statement| statement.contains("TABLOCK,HOLDLOCK"))
                    );
                }
                if receipt == Receipt::ChangedCatalog {
                    assert!(!log.iter().any(|statement| statement == "SELECT synthetic"));
                }
            }
        }
    }

    #[test]
    fn active_extension_mssql_binds_every_guard_and_cas_relation_before_payload() {
        let pair = MetadataPair::ActiveExtension;
        for receipt in [
            Receipt::Complete,
            Receipt::Filtered,
            Receipt::ExternalTable,
            Receipt::RemoteArchiveTable,
            Receipt::ChangedCatalog,
            Receipt::MissingLock,
            Receipt::UnconfirmedRollback,
        ] {
            let log = Arc::new(Mutex::new(Vec::new()));
            let session = Synthetic {
                receipt,
                tx: (0, 0),
                admission_calls: 0,
                log: Arc::clone(&log),
            };
            let target = SqlTarget {
                server: "synthetic".into(),
                database: None,
                login: SqlLogin::Integrated,
                trust_server_certificate: false,
            };
            let result = held_read_scope(target, session, "fixture]db", pair, |sql, counts| {
                assert_eq!(counts.len(), pair.tables().len());
                for name in pair.tables() {
                    assert!(counts.contains_key(name));
                }
                Ok(sql.client().unwrap().query_rows("SELECT synthetic", &[])?[0].i64(0)?)
            });
            let log = log.lock().unwrap();
            if receipt == Receipt::Complete {
                assert_eq!(result.unwrap(), 42);
                let admitted = log
                    .iter()
                    .rposition(|query| query == &pair.admission())
                    .unwrap();
                let read = log
                    .iter()
                    .position(|query| query == "SELECT synthetic")
                    .unwrap();
                assert!(admitted < read);
                for name in pair.tables() {
                    let lock = log
                        .iter()
                        .position(|query| {
                            query.contains(&format!(".dbo.[{name}] WITH (TABLOCK,HOLDLOCK)"))
                        })
                        .unwrap();
                    assert!(lock < admitted);
                }
            } else {
                assert!(result.is_err());
                if receipt != Receipt::UnconfirmedRollback {
                    assert!(!log.iter().any(|query| query == "SELECT synthetic"));
                }
            }
            assert!(log.iter().any(|query| query == ROLLBACK));
        }
    }

    #[test]
    fn generation_id_mssql_count_locks_the_base_table() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut session = Synthetic {
            receipt: Receipt::Complete,
            tx: (1, 1),
            admission_calls: 0,
            log: Arc::clone(&log),
        };
        lock_table(&mut session, "fixture]db", "Config").unwrap();
        assert!(
            log.lock()
                .unwrap()
                .iter()
                .any(|statement| statement.contains("TABLOCK,HOLDLOCK")
                    && statement.contains("OPTION (EXPAND VIEWS)")),
            "base table lock can be replaced by a view"
        );
    }

    #[test]
    fn scope_reader_sql_enables_trust_from_resolved_settings_when_flag_is_absent() {
        let common = Common::default();
        assert!(!common.trust_server_certificate);
        let mut config = ConnectionConfig {
            dbms: "MSSQLServer".into(),
            db_server: "localhost".into(),
            db_name: "demo".into(),
            db_user: None,
            db_pwd: None,
            password_source: None,
            native_config: None,
            format: crate::cli::InfobaseConfigFormat::Xml,
            legacy_adapter: crate::adapters::mssql_legacy::MssqlLegacyAdapter::from_legacy_selector(
                crate::cli::InfobaseConfigSourceVersion::V2_20,
            ),
            xml_version_given: true,
            file_infobase: None,
            file_platform: None,
            postgres_snapshot: None,
            trust_server_certificate: false,
        };
        assert!(
            !scope_reader_sql(&common, &config)
                .unwrap()
                .trust_server_certificate()
        );
        config.trust_server_certificate = true;
        assert!(
            scope_reader_sql(&common, &config)
                .unwrap()
                .trust_server_certificate()
        );
    }
}
