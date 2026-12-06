//! Discard a prepared main configuration without publishing or repairing it.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::service_cache::configuration_rows as service;

use super::{Operation, parse::Common, read_requested_password, sql_server_name};
use crate::infobase::{ConnectionRequest, PlatformNeed, resolve_connection};
use crate::sql::postgres::{PgClient, PgConnection, decode_bytea};
use crate::sql::{ScriptVariables, SqlExec, SqlOptions, SqlRow, SqlSession, SqlValue};

const RESET: Operation = Operation {
    command: "infobase config reset",
    title: "Возврат к конфигурации базы данных",
    ended: "завершен",
};

pub(super) fn run(mut common: Common) -> i32 {
    RESET.start();
    if let Err(error) = read_requested_password(&mut common) {
        return RESET.fail_with(&error, None);
    }
    match execute(&common) {
        Ok(removed) => RESET.succeed(None, &removed),
        Err(error) => RESET.fail_with(&format!("{error:#}"), None),
    }
}

fn execute(common: &Common) -> Result<usize> {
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
    if let Some(path) = config.file_infobase.as_deref() {
        return file(path);
    }
    if let Some(target) = config.postgres()? {
        return PgClient::new(target).with_session(postgres);
    }
    ensure!(
        config.dbms.eq_ignore_ascii_case("MSSQLServer"),
        "unsupported reset backend"
    );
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

/// Only headers and the staged versions payload are needed for admission.
struct Part {
    name: String,
    part: u32,
    total: u64,
    length: Option<u64>,
    versions: Option<Vec<u8>>,
}

fn census(parts: Vec<Part>, staged: bool) -> Result<(BTreeSet<String>, Option<Vec<u8>>)> {
    let mut rows = BTreeMap::<String, BTreeMap<u32, Part>>::new();
    let mut names = BTreeMap::<String, String>::new();
    for part in parts {
        ensure!(!part.name.is_empty(), "empty configuration row name");
        let canonical = part.name.to_ascii_lowercase();
        let spelling = names.entry(canonical).or_insert_with(|| part.name.clone());
        ensure!(*spelling == part.name, "ambiguous configuration row name");
        ensure!(
            rows.entry(part.name.clone())
                .or_default()
                .insert(part.part, part)
                .is_none(),
            "duplicate configuration row part"
        );
    }
    let mut version_payload = None;
    for (name, parts) in &rows {
        let total = parts
            .values()
            .next()
            .context("empty configuration row")?
            .total;
        let mut physical_length = 0u64;
        for (expected, (number, part)) in parts.iter().enumerate() {
            ensure!(
                *number as usize == expected && part.total == total,
                "incomplete configuration row {name}"
            );
            if staged {
                physical_length = physical_length
                    .checked_add(part.length.context("missing staged part length")?)
                    .context("staged row length overflow")?;
            }
        }
        ensure!(
            !staged || physical_length == total,
            "incomplete staged row {name}: physical length differs from DataSize"
        );
        if name.eq_ignore_ascii_case(service::VERSIONS)
            && parts.values().any(|part| part.versions.is_some())
        {
            let mut payload = Vec::new();
            for part in parts.values() {
                payload.extend_from_slice(
                    part.versions
                        .as_deref()
                        .context("incomplete versions payload")?,
                );
            }
            ensure!(
                payload.len() as u64 == total,
                "incomplete versions row size"
            );
            version_payload = Some(payload);
        }
    }
    Ok((rows.into_keys().collect(), version_payload))
}

fn admit(active: Vec<Part>, staged: Vec<Part>) -> Result<()> {
    let (active, _) = census(active, false)?;
    let (staged, versions) = census(staged, true)?;
    crate::mssql_dump::config_save::validate_reset_inventory(&active, &staged, versions.as_deref())
}

fn file(path: &std::path::Path) -> Result<usize> {
    let mut session = ibcmd_filedb::open_for_write(path)?;
    let active = session.config_headers("CONFIG")?;
    let staged = session.config_rows("CONFIGSAVE")?;
    let count = staged.len();
    let convert = |row: ibcmd_filedb::ConfigRow, saved: bool| Part {
        length: saved.then_some(row.binary.len() as u64),
        versions: (saved && row.file_name.eq_ignore_ascii_case(service::VERSIONS))
            .then_some(row.binary),
        name: row.file_name,
        part: row.part_no,
        total: row.data_size,
    };
    admit(
        active.into_iter().map(|row| convert(row, false)).collect(),
        staged.into_iter().map(|row| convert(row, true)).collect(),
    )?;
    crate::cancel::check()?;
    if count != 0 {
        // The existing writer proves page ownership, exact table readback,
        // untouched other pages and descriptor binding before publication.
        session.replace_checked("CONFIGSAVE", &[], || {
            crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
        })?;
    }
    Ok(count)
}

fn pg_count(connection: &mut PgConnection, query: &str) -> Result<usize> {
    let mut count = None;
    connection.query(query, &mut |row| {
        ensure!(count.is_none(), "nonunique reset count");
        count = Some(
            std::str::from_utf8(
                row.first()
                    .and_then(Option::as_deref)
                    .context("missing reset count")?,
            )?
            .parse::<usize>()?,
        );
        Ok(())
    })?;
    count.context("missing reset count")
}

fn pg_parts(connection: &mut PgConnection, saved: bool) -> Result<Vec<Part>> {
    let (table, body, length) = if saved {
        (
            "public.configsave",
            "CASE WHEN lower(filename::text)='versions' THEN encode(binarydata,'hex') END",
            "octet_length(binarydata)",
        )
    } else {
        ("public.config", "NULL::text", "NULL::bigint")
    };
    let mut parts = Vec::new();
    connection.query(
        &format!("SELECT filename::text,partno,datasize,{body},{length} FROM {table}"),
        &mut |row| {
            let text = |i: usize| -> Result<&str> {
                Ok(std::str::from_utf8(
                    row.get(i)
                        .and_then(Option::as_deref)
                        .context("missing reset row header")?,
                )?)
            };
            parts.push(Part {
                name: text(0)?.to_owned(),
                part: text(1)?.parse()?,
                total: text(2)?.parse()?,
                length: row
                    .get(4)
                    .and_then(Option::as_deref)
                    .map(|bytes| {
                        Ok::<_, anyhow::Error>(std::str::from_utf8(bytes)?.parse::<u64>()?)
                    })
                    .transpose()?,
                versions: row
                    .get(3)
                    .and_then(Option::as_deref)
                    .map(decode_bytea)
                    .transpose()?,
            });
            Ok(())
        },
    )?;
    Ok(parts)
}

fn postgres(connection: &mut PgConnection) -> Result<usize> {
    connection.query("BEGIN", &mut |_| Ok(()))?;
    let result = (|| {
        connection.query("SET LOCAL search_path=pg_catalog,public", &mut |_| Ok(()))?;
        connection.query(
            "LOCK TABLE public.config,public.configsave IN SHARE ROW EXCLUSIVE MODE NOWAIT",
            &mut |_| Ok(()),
        )?;
        ensure!(
            pg_count(
                connection,
                "SELECT count(*) FROM pg_class WHERE oid IN ('public.config'::regclass,'public.configsave'::regclass) AND relkind='r' AND NOT relrowsecurity"
            )? == 2,
            "reset requires ordinary main configuration tables without row-level security"
        );
        ensure!(
            pg_count(
                connection,
                "SELECT count(*) FROM pg_inherits WHERE inhparent IN ('public.config'::regclass,'public.configsave'::regclass) OR inhrelid IN ('public.config'::regclass,'public.configsave'::regclass)"
            )? == 0,
            "reset refuses inherited configuration tables"
        );
        let active = pg_parts(connection, false)?;
        let stage = pg_parts(connection, true)?;
        let count = stage.len();
        admit(active, stage)?;
        crate::cancel::check()?;
        if count != 0 {
            ensure!(
                pg_count(
                    connection,
                    "SELECT count(*) FROM pg_trigger WHERE tgrelid='public.configsave'::regclass AND NOT tgisinternal AND tgenabled<>'D'"
                )? == 0
                    && pg_count(
                        connection,
                        "SELECT count(*) FROM pg_constraint WHERE contype='f' AND confrelid='public.configsave'::regclass AND confdeltype IN ('c','n','d')"
                    )? == 0
                    && pg_count(
                        connection,
                        "SELECT count(*) FROM pg_rewrite WHERE ev_class='public.configsave'::regclass"
                    )? == 0,
                "reset refuses ConfigSave with unclassified deletion side effects"
            );
            connection.query("DELETE FROM public.configsave", &mut |_| Ok(()))?;
        }
        ensure!(
            pg_count(connection, "SELECT count(*) FROM public.configsave")? == 0,
            "reset stage is not empty"
        );
        crate::cancel::check()?;
        Ok(count)
    })();
    match result {
        Ok(count) => {
            connection
                .query("COMMIT", &mut |_| Ok(()))
                .context("PostgreSQL reset COMMIT outcome could not be confirmed")?;
            Ok(count)
        }
        Err(error) => {
            let rollback = connection.query("ROLLBACK", &mut |_| Ok(()));
            match rollback {
                Ok(()) => Err(error),
                Err(rollback) => Err(error.context(format!(
                    "PostgreSQL reset rollback could not be confirmed: {rollback:#}"
                ))),
            }
        }
    }
}

fn sql_parts(session: &mut dyn SqlSession, table: &str) -> Result<Vec<Part>> {
    let mut parts = Vec::new();
    let mut each = |row: SqlRow| {
        parts.push(Part {
            name: row.text(0)?.to_owned(),
            part: u32::try_from(row.i64(1)?)?,
            total: u64::try_from(row.i64(2)?)?,
            length: match row.value(4)? {
                SqlValue::Null => None,
                _ => Some(u64::try_from(row.i64(4)?)?),
            },
            versions: match row.value(3)? {
                SqlValue::Null => None,
                _ => Some(row.binary(3)?.to_vec()),
            },
        });
        Ok(())
    };
    session.read_rows(
        &format!("SELECT FileName,PartNo,DataSize,VersionPart,PartLength FROM {table}"),
        &[],
        &mut each,
    )?;
    Ok(parts)
}

fn mssql_work(database: &str) -> Result<String> {
    let database = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    // Capture the complete census under the same locks as the deletion.
    // Rust's precommit observer validates those captured headers and versions.
    // A refused proof rolls back the still-open transaction.
    Ok(format!(
        "USE {database};\nSET XACT_ABORT ON; SET NOCOUNT ON; SET LOCK_TIMEOUT 0;\nBEGIN TRANSACTION;\n\
         IF OBJECT_ID(N'dbo.Config',N'U') IS NULL OR OBJECT_ID(N'dbo.ConfigSave',N'U') IS NULL THROW 57340,'missing main configuration tables',1;\n\
         DECLARE @active bigint,@saved bigint;\n\
         SELECT @active=COUNT_BIG(*) FROM dbo.Config WITH(TABLOCKX,HOLDLOCK);\n\
         SELECT @saved=COUNT_BIG(*) FROM dbo.ConfigSave WITH(TABLOCKX,HOLDLOCK);\n\
         IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL EXEC(N'IF EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.security_policies s ON s.object_id=p.object_id WHERE s.is_enabled=1 AND p.target_object_id IN (OBJECT_ID(N''dbo.Config''),OBJECT_ID(N''dbo.ConfigSave''))) THROW 57342,''unclassified configuration row-level security'',1;');\n\
         IF COL_LENGTH(N'sys.tables',N'temporal_type') IS NOT NULL EXEC(N'IF EXISTS(SELECT 1 FROM sys.tables WHERE object_id=OBJECT_ID(N''dbo.ConfigSave'') AND temporal_type<>0) THROW 57343,''unclassified ConfigSave temporal history'',1;');\n\
         SELECT CONVERT(nvarchar(max),FileName) AS FileName,CONVERT(bigint,PartNo) AS PartNo,CONVERT(bigint,DataSize) AS DataSize,CAST(NULL AS varbinary(max)) AS VersionPart,CAST(NULL AS bigint) AS PartLength INTO #ibcmd_reset_active FROM dbo.Config;\n\
         SELECT CONVERT(nvarchar(max),FileName) AS FileName,CONVERT(bigint,PartNo) AS PartNo,CONVERT(bigint,DataSize) AS DataSize,CASE WHEN LOWER(FileName)=N'versions' THEN CONVERT(varbinary(max),BinaryData) END AS VersionPart,CONVERT(bigint,DATALENGTH(BinaryData)) AS PartLength INTO #ibcmd_reset_saved FROM dbo.ConfigSave;\n\
         IF @saved<>0 BEGIN\n\
           IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo.ConfigSave') AND is_disabled=0) OR EXISTS(SELECT 1 FROM sys.foreign_keys WHERE referenced_object_id=OBJECT_ID(N'dbo.ConfigSave') AND delete_referential_action<>0) THROW 57341,'unclassified ConfigSave deletion side effects',1;\n\
           DELETE FROM dbo.ConfigSave;\n\
         END;"
    ))
}

fn mssql(sql: &SqlExec, database: &str) -> Result<usize> {
    let client = sql
        .client()
        .context("reset requires the built-in SQL Server client")?;
    let mut removed = None;
    let work = mssql_work(database)?;
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
        let active = sql_parts(session, "#ibcmd_reset_active")?;
        let staged = sql_parts(session, "#ibcmd_reset_saved")?;
        let count = staged.len();
        admit(active, staged)?;
        let rows = session.query_rows("SELECT COUNT_BIG(*) FROM dbo.ConfigSave", &[])?;
        ensure!(
            rows.len() == 1 && rows[0].i64(0)? == 0,
            "reset stage is not empty"
        );
        crate::cancel::check()?;
        removed = Some(count);
        Ok(())
    })?;
    removed.context("reset commit has no admitted stage census")
}
