//! Native local extension inventory from one protected active registry view.
use anyhow::{Context, Result, bail, ensure};
use ibcmd_mssql_extensions::registry::{NativeRegistryEntry, render_native_registry};
use ibcmd_schema::extension_registry::{
    ExtensionRegistryLayout as L, SqlExtensionStorageLayout as S,
};
use std::{collections::BTreeSet, io::Write};

use super::{
    EXIT_FAILED, EXIT_UNSUPPORTED, parse::Common, read_requested_password, sql_server_name,
};
use crate::{
    infobase::{ConnectionRequest, PlatformNeed, resolve_connection},
    sql::{
        ScriptVariables, SqlExec, SqlOptions, SqlSession,
        postgres::{PgClient, PgConnection, PgTarget, TransactionStatus, decode_bytea},
    },
};

pub(super) fn run(mut common: Common, name: Option<String>) -> i32 {
    if let Err(error) = read_requested_password(&mut common) {
        eprintln!("[ERROR] {error}");
        return EXIT_FAILED;
    }
    let result = (|| -> Result<Option<String>> {
        Ok(render_native_registry(
            read(&common)?,
            name.as_deref(),
            cfg!(windows),
        )?)
    })();
    match result {
        Ok(Some(output)) => match std::io::stdout().lock().write_all(output.as_bytes()) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("[ERROR] {error}");
                EXIT_FAILED
            }
        },
        Ok(None) => {
            let name = name.expect("only a named query can be absent");
            let ending = if cfg!(windows) { "\r\n" } else { "\n" };
            let _ = write!(
                std::io::stderr().lock(),
                "[ERROR] Операция не может быть выполнена, так как расширение конфигурации '{name}' не найдено.{ending}"
            );
            EXIT_UNSUPPORTED
        }
        Err(error) => {
            eprintln!("[ERROR] {error:#}");
            EXIT_FAILED
        }
    }
}

fn read(common: &Common) -> Result<Vec<NativeRegistryEntry>> {
    let server = common.db_server.as_deref().map(sql_server_name);
    let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
    let config = resolve_connection(ConnectionRequest {
        settings: common.settings.as_deref(),
        native_config: common.native_config.as_deref(),
        format: None,
        platform: common.platform,
        source_version: common.source_version,
        db_path: common.db_path.as_deref(),
        dbms: common.dbms.as_deref(),
        db_server: server.as_deref(),
        db_name: common.db_name.as_deref(),
        db_user: common.db_user.as_deref(),
        db_pwd: common.db_pwd.as_deref(),
        db_pwd_env: password_env,
        need: PlatformNeed::Given,
    })?;
    if let Some(path) = &config.file_infobase {
        let mut db = ibcmd_filedb::FileDb::open(path)?;
        return db
            .extension_registry_inventory()?
            .into_iter()
            .map(|row| {
                crate::cancel::check()?;
                Ok(NativeRegistryEntry::from_fields(
                    row.physical_id,
                    row.name,
                    i64::from(row.order),
                    i64::from(row.purpose),
                    i64::from(row.scope),
                    row.used_in_distributed_infobase,
                    &row.zipped_info,
                )?)
            })
            .collect();
    }
    if let Some(target) = config.postgres()? {
        return postgres(&target);
    }
    crate::infobase::ensure_mssql(&config.dbms)?;
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &config.db_server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env,
        trust_server_certificate: common.trust_server_certificate,
    })?;
    mssql(&sql, &config.db_name)
}

/// Bound the actual wire envelopes and scalar widths, not CAS bodies. Row
/// count uses checked allocation rather than silently truncating the result.
pub(super) fn reserve_entries(
    count: i64,
    max_name: i64,
    max_blob: i64,
    max_master: i64,
    sql_server: bool,
) -> Result<(usize, Vec<NativeRegistryEntry>)> {
    let count = usize::try_from(count)?;
    let name_width = if sql_server { 2 } else { 4 };
    let master_width = if sql_server { 2 } else { 1 };
    ensure!(
        usize::try_from(max_name)? <= S::EXTENSION_NAME_UTF16_UNITS * name_width,
        "extension name exceeds the native field width"
    );
    ensure!(
        usize::try_from(max_blob)? <= L::MAX_ENVELOPE_BYTES,
        "extension registry envelope exceeds its measured encoding"
    );
    ensure!(
        usize::try_from(max_master)? <= L::EMPTY_FILE_MASTER_NODE.len() * master_width,
        "unclassified extension master-node state"
    );
    let mut rows = Vec::new();
    rows.try_reserve_exact(count)
        .context("cannot allocate complete extension inventory")?;
    Ok((count, rows))
}

fn mssql(sql: &SqlExec, database: &str) -> Result<Vec<NativeRegistryEntry>> {
    let client = sql
        .client()
        .context("extension inventory requires the built-in SQL Server client")?;
    let database = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    let work = format!(
        "USE {database}; SET XACT_ABORT ON; SET NOCOUNT ON; SET LOCK_TIMEOUT 0; BEGIN TRANSACTION;\n\
        IF OBJECT_ID(N'dbo._ExtensionsInfo',N'U') IS NULL OR OBJECT_ID(N'dbo._ExtensionsInfoNGS',N'U') IS NULL THROW 57350,'missing ordinary extension registry tables',1;\n\
        IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') AND ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)<>1) THROW 57351,'extension inventory requires complete database metadata and security visibility',1;\n\
        DECLARE @active bigint,@next bigint;\n\
        SELECT @active=COUNT_BIG(*) FROM dbo._ExtensionsInfo WITH (TABLOCK,HOLDLOCK);\n\
        SELECT @next=COUNT_BIG(*) FROM dbo._ExtensionsInfoNGS WITH (TABLOCK,HOLDLOCK);\n\
        IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL EXEC(N'IF EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.security_policies s ON s.object_id=p.object_id WHERE s.is_enabled=1 AND p.target_object_id IN (OBJECT_ID(N''dbo._ExtensionsInfo''),OBJECT_ID(N''dbo._ExtensionsInfoNGS''))) THROW 57352,''unclassified extension registry row-level security'',1;');\n\
        IF @next<>0 THROW 57353,'prepared next-generation extension registry is not supported',1;"
    );
    let mut result = None;
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
        result = Some(mssql_inventory(session)?);
        Ok(())
    })?;
    result.context("extension inventory did not read a held SQL snapshot")
}

/// Caller owns the ordinary unfiltered registry and next-generation locks.
pub(super) fn mssql_inventory(session: &mut dyn SqlSession) -> Result<Vec<NativeRegistryEntry>> {
    mssql_layout(session)?;
    let census = session.query_rows("SELECT COUNT_BIG(*), COALESCE(MAX(DATALENGTH(_ExtName)),0), COALESCE(MAX(DATALENGTH(_ExtensionZippedInfo)),0), COALESCE(MAX(DATALENGTH(_MasterNode)),0) FROM dbo._ExtensionsInfo", &[])?;
    let [census] = census.as_slice() else {
        bail!("invalid extension registry census");
    };
    ensure!(
        census.values.len() == 4,
        "invalid extension registry census width"
    );
    let (count, mut entries) = reserve_entries(
        census.i64(0)?,
        census.i64(1)?,
        census.i64(2)?,
        census.i64(3)?,
        true,
    )?;
    session.read_rows("SELECT CONVERT(varbinary(max),_IDRRef),CONVERT(nvarchar(max),_ExtName),CONVERT(bigint,_ExtensionOrder),CONVERT(bigint,_ExtensionUsePurpose),CONVERT(bigint,_ExtensionScope),CONVERT(varbinary(max),_UsedInDistributedInfoBase),CONVERT(varbinary(max),_ExtensionZippedInfo),CONVERT(nvarchar(max),_MasterNode) FROM dbo._ExtensionsInfo", &[], &mut |row| {
        crate::cancel::check()?;
        ensure!(row.values.len()==8 && entries.len()<count, "extension registry census differs");
        ensure!(row.text(7)? == L::EMPTY_FILE_MASTER_NODE, "unclassified extension master-node state");
        let id = row.binary(0)?.try_into().context("invalid extension registry identity width")?;
        let distributed = match row.binary(5)? { [0] => false, [1] => true, _ => bail!("invalid extension distributed-use flag") };
        entries.push(NativeRegistryEntry::from_fields(id, row.text(1)?.to_owned(), row.i64(2)?, row.i64(3)?, row.i64(4)?, distributed, row.binary(6)?)?);
        Ok(())
    })?;
    ensure!(entries.len() == count, "extension registry census differs");
    crate::cancel::check()?;
    Ok(entries)
}

pub(super) fn mssql_layout(session: &mut dyn SqlSession) -> Result<()> {
    let mut seen = BTreeSet::new();
    session.read_rows("SELECT OBJECT_NAME(c.object_id),CONVERT(bigint,c.column_id),c.name,t.name,CONVERT(bigint,c.max_length),CONVERT(bigint,c.precision),CONVERT(bigint,c.scale),CONVERT(bigint,CASE WHEN c.is_nullable=0 AND c.is_computed=0 AND c.is_identity=0 AND c.is_sparse=0 AND c.is_hidden=0 AND c.is_filestream=0 AND c.generated_always_type=0 AND c.user_type_id=c.system_type_id AND t.is_user_defined=0 THEN 1 ELSE 0 END) FROM sys.columns c JOIN sys.types t ON t.user_type_id=c.user_type_id WHERE c.object_id IN (OBJECT_ID(N'dbo._ExtensionsInfo',N'U'),OBJECT_ID(N'dbo._ExtensionsInfoNGS',N'U'))", &[], &mut |row| {
        ensure!(row.values.len()==8, "invalid extension registry catalog result");
        let table = row.text(0)?;
        let ordinal = usize::try_from(row.i64(1)?)?;
        let expected = ordinal.checked_sub(1).and_then(|ordinal| S::MSSQL_REGISTRY_COLUMNS.get(ordinal));
        ensure!(matches!(table,"_ExtensionsInfo"|"_ExtensionsInfoNGS") && seen.insert((table.to_owned(),ordinal)), "unclassified extension registry catalog");
        ensure!(expected==Some(&(row.text(2)?,row.text(3)?,row.i64(4)?,row.i64(5)?,row.i64(6)?)) && row.i64(7)?==1, "unclassified SQL Server extension registry column {table}/{ordinal}");
        Ok(())
    })?;
    ensure!(
        seen.len() == 2 * S::MSSQL_REGISTRY_COLUMNS.len(),
        "incomplete extension registry catalog"
    );
    Ok(())
}

fn postgres(target: &PgTarget) -> Result<Vec<NativeRegistryEntry>> {
    with_pg_read_snapshot(target, |connection| {
        pg_snapshot_query(
            connection,
            "SET LOCAL search_path=pg_catalog,public",
            &mut |_| Ok(()),
        )?;
        pg_snapshot_query(connection, "SET LOCAL row_security=off", &mut |_| Ok(()))?;
        pg_snapshot_query(
            connection,
            "LOCK TABLE public._extensionsinfo, public._extensionsinfongs IN ACCESS SHARE MODE",
            &mut |_| Ok(()),
        )?;
        postgres_inventory(connection)
    })
}

/// Keep one dedicated read-only PostgreSQL transaction for an entire source
/// capture. The producer may stage private filesystem output, but the caller
/// may publish it only after this function confirms COMMIT.
pub(super) fn with_pg_read_snapshot<T>(
    target: &PgTarget,
    capture: impl FnOnce(&mut PgConnection) -> Result<T>,
) -> Result<T> {
    PgClient::new(target.clone()).with_session(|connection| {
        let result = (|| -> Result<T> {
            ensure!(
                connection.transaction_status() == Some(TransactionStatus::Idle),
                "PostgreSQL registry session is not initially idle"
            );
            pg_transaction_command(
                connection,
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
                "BEGIN",
                TransactionStatus::InTransaction,
            )?;
            let captured = capture(connection)?;
            require_pg_snapshot(connection)?;
            pg_transaction_command(connection, "COMMIT", "COMMIT", TransactionStatus::Idle)?;
            Ok(captured)
        })();
        result.map_err(|error| abort_pg_snapshot(connection, error))
    })
}

fn abort_pg_snapshot(connection: &mut PgConnection, error: anyhow::Error) -> anyhow::Error {
    match connection.transaction_status() {
        Some(TransactionStatus::Idle) => error,
        Some(TransactionStatus::InTransaction | TransactionStatus::FailedTransaction) => {
            match pg_transaction_command(
                connection,
                "ROLLBACK",
                "ROLLBACK",
                TransactionStatus::Idle,
            ) {
                Ok(()) => error,
                Err(rollback) => {
                    connection.disconnect();
                    error.context(format!(
                        "PostgreSQL registry snapshot rollback could not be confirmed; session closed: {rollback:#}"
                    ))
                }
            }
        }
        None => {
            // An undrained or failed connection has no proved transaction
            // state. Do not send another query on it.
            connection.disconnect();
            error.context("PostgreSQL registry snapshot transaction state could not be confirmed; session closed")
        }
    }
}

/// The completion tag and the final ReadyForQuery state are independent
/// witnesses. In particular COMMIT can return ROLLBACK when the transaction
/// was aborted, even without an ErrorResponse. Never publish that inventory.
fn pg_transaction_command(
    connection: &mut PgConnection,
    sql: &str,
    expected_tag: &str,
    expected_status: TransactionStatus,
) -> Result<()> {
    let tags = connection.query_with_tags(sql, &mut |_| {
        bail!("unexpected PostgreSQL registry transaction command row")
    })?;
    ensure!(
        tags == [expected_tag] && connection.transaction_status() == Some(expected_status),
        "PostgreSQL did not confirm registry snapshot {expected_tag}"
    );
    Ok(())
}

pub(super) fn require_pg_snapshot(connection: &PgConnection) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "PostgreSQL lost its extension registry snapshot"
    );
    Ok(())
}

/// Every statement of the held reader must still belong to its transaction.
/// The shared catalog and inventory helpers already require their caller to
/// own this transaction (including the named export and update protections).
fn pg_snapshot_query(
    connection: &mut PgConnection,
    sql: &str,
    each: &mut dyn FnMut(Vec<Option<Vec<u8>>>) -> Result<()>,
) -> Result<()> {
    require_pg_snapshot(connection)?;
    connection.query(sql, each)?;
    require_pg_snapshot(connection)
}

/// Read registry under the caller's already-held ordinary-table snapshot.
pub(super) fn postgres_inventory(
    connection: &mut PgConnection,
) -> Result<Vec<NativeRegistryEntry>> {
    postgres_layout(connection)?;
    let mut next = None;
    pg_snapshot_query(
        connection,
        "SELECT count(*) FROM ONLY public._extensionsinfongs",
        &mut |row| {
            ensure!(
                next.is_none() && row.len() == 1,
                "invalid next-generation registry census"
            );
            next = Some(pg_number(&row, 0)?);
            Ok(())
        },
    )?;
    ensure!(
        next == Some(0),
        "prepared next-generation extension registry is not supported"
    );
    let mut census = None;
    pg_snapshot_query(
        connection,
        "SELECT count(*),coalesce(max(octet_length(_extname::text)),0),coalesce(max(octet_length(_extensionzippedinfo)),0),coalesce(max(octet_length(_masternode::text)),0) FROM ONLY public._extensionsinfo",
        &mut |row| {
            ensure!(
                census.is_none() && row.len() == 4,
                "invalid extension registry census"
            );
            census = Some((
                pg_number(&row, 0)?,
                pg_number(&row, 1)?,
                pg_number(&row, 2)?,
                pg_number(&row, 3)?,
            ));
            Ok(())
        },
    )?;
    let (count, a, b, c) = census.context("missing extension registry census")?;
    let (count, mut entries) = reserve_entries(count, a, b, c, false)?;
    pg_snapshot_query(
        connection,
        "SELECT encode(_idrref,'hex'),_extname::text,_extensionorder::bigint,_extensionusepurpose::bigint,_extensionscope::bigint,_usedindistributedinfobase,encode(_extensionzippedinfo,'hex'),_masternode::text FROM ONLY public._extensionsinfo",
        &mut |row| {
            crate::cancel::check()?;
            ensure!(
                row.len() == 8 && entries.len() < count,
                "extension registry census differs"
            );
            ensure!(
                pg_text(&row, 7)? == L::EMPTY_FILE_MASTER_NODE,
                "unclassified extension master-node state"
            );
            let id: [u8; 16] = pg_binary(&row, 0)?
                .try_into()
                .map_err(|_| anyhow::anyhow!("invalid extension registry identity width"))?;
            let distributed = match pg_text(&row, 5)? {
                "t" => true,
                "f" => false,
                _ => bail!("invalid extension distributed-use flag"),
            };
            entries.push(NativeRegistryEntry::from_fields(
                id,
                pg_text(&row, 1)?.to_owned(),
                pg_number(&row, 2)?,
                pg_number(&row, 3)?,
                pg_number(&row, 4)?,
                distributed,
                &pg_binary(&row, 6)?,
            )?);
            Ok(())
        },
    )?;
    ensure!(entries.len() == count, "extension registry census differs");
    crate::cancel::check()?;
    Ok(entries)
}

pub(super) fn postgres_layout(connection: &mut PgConnection) -> Result<()> {
    let mut admitted = None;
    pg_snapshot_query(
        connection,
        "SELECT count(*)=2 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_inherits WHERE inhparent IN ('public._extensionsinfo'::regclass,'public._extensionsinfongs'::regclass) OR inhrelid IN ('public._extensionsinfo'::regclass,'public._extensionsinfongs'::regclass)) FROM pg_catalog.pg_class WHERE oid IN ('public._extensionsinfo'::regclass,'public._extensionsinfongs'::regclass) AND relkind='r' AND NOT relrowsecurity AND NOT relforcerowsecurity",
        &mut |row| {
            ensure!(
                row.len() == 1 && admitted.is_none(),
                "invalid extension registry admission result"
            );
            admitted = Some(pg_text(&row, 0)? == "t");
            Ok(())
        },
    )?;
    ensure!(
        admitted == Some(true),
        "extension inventory requires ordinary, unfiltered registry tables"
    );
    let mut seen = BTreeSet::new();
    pg_snapshot_query(
        connection,
        "SELECT c.relname::text,a.attnum,a.attname::text,n.nspname::text,t.typname::text,a.atttypmod,CASE WHEN a.attnotnull AND NOT a.attisdropped AND a.attgenerated='' AND a.attidentity='' THEN 1 ELSE 0 END FROM pg_catalog.pg_class c JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid JOIN pg_catalog.pg_type t ON t.oid=a.atttypid JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE c.oid IN ('public._extensionsinfo'::regclass,'public._extensionsinfongs'::regclass) AND a.attnum>0",
        &mut |row| {
            ensure!(row.len() == 7, "invalid extension registry catalog result");
            let table = pg_text(&row, 0)?;
            let ordinal = usize::try_from(pg_number(&row, 1)?)?;
            let expected = ordinal
                .checked_sub(1)
                .and_then(|ordinal| S::POSTGRES_REGISTRY_COLUMNS.get(ordinal));
            ensure!(
                matches!(table, "_extensionsinfo" | "_extensionsinfongs")
                    && seen.insert((table.to_owned(), ordinal)),
                "unclassified extension registry catalog"
            );
            ensure!(
                expected
                    == Some(&(
                        pg_text(&row, 2)?,
                        pg_text(&row, 3)?,
                        pg_text(&row, 4)?,
                        pg_number(&row, 5)?
                    ))
                    && pg_number(&row, 6)? == 1,
                "unclassified PostgreSQL extension registry column {table}/{ordinal}"
            );
            Ok(())
        },
    )?;
    ensure!(
        seen.len() == 2 * S::POSTGRES_REGISTRY_COLUMNS.len(),
        "incomplete extension registry catalog"
    );
    Ok(())
}

pub(super) fn pg_text(row: &[Option<Vec<u8>>], column: usize) -> Result<&str> {
    let bytes = row
        .get(column)
        .and_then(Option::as_deref)
        .context("missing extension registry field")?;
    Ok(std::str::from_utf8(bytes)?)
}
pub(super) fn pg_number(row: &[Option<Vec<u8>>], column: usize) -> Result<i64> {
    Ok(pg_text(row, column)?.parse()?)
}
pub(super) fn pg_binary(row: &[Option<Vec<u8>>], column: usize) -> Result<Vec<u8>> {
    Ok(decode_bytea(pg_text(row, column)?.as_bytes())?)
}
