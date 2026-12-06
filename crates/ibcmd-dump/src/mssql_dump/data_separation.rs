//! Read-only declarative separator names: no tenant value, user or data row.
use super::{
    config_check::{Part, assemble},
    config_dump_info, config_save,
};
use crate::sql::{
    ScriptVariables, SqlExec, SqlSession,
    postgres::{
        PgClient, PgConnection, PgTarget, TransactionCommand, TransactionStatus, decode_bytea,
    },
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    root::{ConfigurationShape, export as root, validate_service_version_plain},
    simple::export::common_attribute_separator_identity,
};
use ibcmd_restructure::{
    configuration_service::{parse_root_plain, parse_versions_plain},
    service_cache::configuration_rows as service,
};
use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as Layout;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, Eq, PartialEq)]
struct Header {
    name: String,
    number: u32,
    total: u64,
    attributes: u32,
}
type Census = BTreeMap<(String, u32), Header>;

fn census(headers: Vec<Header>) -> Result<Census> {
    let mut rows = BTreeMap::new();
    let mut spellings = BTreeMap::new();
    for header in headers {
        crate::cancel::check()?;
        ensure!(!header.name.is_empty(), "empty Config row name");
        let spelling = spellings
            .entry(header.name.to_lowercase())
            .or_insert_with(|| header.name.clone());
        ensure!(*spelling == header.name, "ambiguous Config row name");
        ensure!(
            rows.insert((header.name.clone(), header.number), header)
                .is_none(),
            "duplicate Config part header"
        );
    }
    let mut prior: Option<&Header> = None;
    for header in rows.values() {
        if let Some(previous) = prior.filter(|previous| previous.name == header.name) {
            ensure!(
                previous.number.checked_add(1) == Some(header.number)
                    && previous.total == header.total
                    && previous.attributes == header.attributes,
                "inconsistent Config multipart header"
            );
        } else {
            ensure!(header.number == 0, "Config row is missing its first part");
        }
        prior = Some(header);
    }
    Ok(rows)
}

fn selected_rows(
    all: &Census,
    names: &BTreeSet<String>,
    fetch: &mut impl FnMut(&BTreeSet<String>) -> Result<Vec<(Header, Vec<u8>)>>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let expected = all
        .iter()
        .filter(|((name, _), _)| names.contains(name))
        .map(|(key, header)| (key.clone(), header.clone()))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        expected
            .values()
            .map(|header| &header.name)
            .collect::<BTreeSet<_>>()
            == names.iter().collect::<BTreeSet<_>>(),
        "declared metadata row is missing from Config"
    );
    let mut actual = Vec::new();
    let mut parts = Vec::new();
    for (header, bytes) in fetch(names)? {
        crate::cancel::check()?;
        ensure!(
            header.attributes == 0,
            "unclassified separator metadata row attributes"
        );
        parts.try_reserve(1)?;
        actual.try_reserve(1)?;
        parts.push(Part {
            name: header.name.clone(),
            number: header.number,
            total: header.total,
            bytes,
        });
        actual.push(header);
    }
    ensure!(
        census(actual)? == expected,
        "selected metadata parts differ from held Config census"
    );
    assemble(parts)
}

fn descriptor(rows: &BTreeMap<String, Vec<u8>>, name: &str) -> Result<Brace> {
    let packed = rows
        .get(name)
        .context("declared metadata descriptor is missing")?;
    let plain = inflate(packed)?;
    parse_row_strict(&plain)
}

fn inflate(packed: &[u8]) -> Result<Vec<u8>> {
    Ok(ibcmd_mssql_extensions::cas::inflate_complete_bytes(
        packed,
        &mut || {
            crate::cancel::check().map_err(|error| {
                ibcmd_mssql_extensions::cas::CasGraphError::Interrupted(error.to_string())
            })
        },
    )?)
}

fn canonical_uuid(raw: &str) -> Result<String> {
    let id = uuid::Uuid::parse_str(raw)?;
    ensure!(
        !id.is_nil() && id.to_string() == raw,
        "invalid declared metadata identity"
    );
    Ok(id.to_string())
}

fn collect_names(
    active: Vec<Header>,
    saved: usize,
    mut fetch: impl FnMut(&BTreeSet<String>) -> Result<Vec<(Header, Vec<u8>)>>,
) -> Result<Vec<String>> {
    ensure!(
        saved == 0,
        "prepared main configuration is not admitted for separator inventory"
    );
    let all = census(active)?;
    let names = all
        .keys()
        .map(|(name, _)| name.clone())
        .collect::<BTreeSet<_>>();
    config_save::validate_reset_inventory(&names, &BTreeSet::new(), None)?;
    ensure!(
        !names
            .iter()
            .any(|name| super::dynamic_generation::is_dynamic_generation_alias(name)),
        "unclassified dynamic configuration history"
    );
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let service_names = [service::ROOT, service::VERSION, service::VERSIONS]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let rows = selected_rows(&all, &service_names, &mut fetch)?;
    let versions = rows
        .get(service::VERSIONS)
        .context("missing versions row")?;
    config_dump_info::validate_effective_inventory(versions, &names)?;
    parse_versions_plain(&inflate(versions)?)?;
    let version = inflate(rows.get(service::VERSION).context("missing version row")?)?;
    let id = canonical_uuid(
        &parse_root_plain(&inflate(
            rows.get(service::ROOT).context("missing root row")?,
        )?)?
        .configuration_uuid,
    )?;
    let root_rows = selected_rows(&all, &BTreeSet::from([id.clone()]), &mut fetch)?;
    let configuration = descriptor(&root_rows, &id)?;
    let facts = root::configuration_service_facts(&configuration)?;
    ensure!(
        facts.uuid == id,
        "configuration descriptor differs from its root identity"
    );
    let profile = if root::stored_shape(&configuration)? == ConfigurationShape::V76 {
        "2.21"
    } else {
        "2.20"
    };
    validate_service_version_plain(&version, facts.compatibility, profile)?;
    let mut seen = BTreeSet::from([id]);
    let mut members = Vec::new();
    for (kind, ids) in facts.children {
        for id in ids {
            crate::cancel::check()?;
            let id = canonical_uuid(&id)?;
            ensure!(
                seen.insert(id.clone()) && names.contains(&id),
                "duplicate or absent declared metadata identity"
            );
            if kind == ibcmd_schema::information_register::COMMON_ATTRIBUTE_KIND {
                members.push(id);
            }
        }
    }
    if members.is_empty() {
        return Ok(Vec::new());
    }
    let selected = members.iter().cloned().collect();
    let rows = selected_rows(&all, &selected, &mut fetch)?;
    let mut output = Vec::new();
    let mut declared = BTreeSet::new();
    for id in members {
        crate::cancel::check()?;
        let (actual, name, separates) =
            common_attribute_separator_identity(&descriptor(&rows, &id)?)?;
        ensure!(
            canonical_uuid(&actual)? == id,
            "CommonAttribute descriptor identity mismatch"
        );
        ensure!(
            !name.is_empty()
                && !name.chars().any(|c| c.is_control() || c.is_whitespace())
                && declared.insert(name.to_lowercase()),
            "invalid or duplicate common attribute name"
        );
        if separates {
            output.try_reserve(1)?;
            output.push(name);
        }
    }
    Ok(output)
}

fn file_header(row: &ibcmd_filedb::ConfigRow) -> Header {
    Header {
        name: row.file_name.clone(),
        number: row.part_no,
        total: row.data_size,
        attributes: row.attributes,
    }
}

fn file(path: &Path) -> Result<Vec<String>> {
    let mut db = ibcmd_filedb::FileDb::open_source(path, || {
        crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
    })?;
    let active = db
        .config_headers("CONFIG")?
        .iter()
        .map(file_header)
        .collect();
    let saved = db.config_headers("CONFIGSAVE")?.len();
    collect_names(active, saved, |names| {
        Ok(db
            .config_rows_named("CONFIG", names)?
            .into_iter()
            .map(|row| (file_header(&row), row.binary))
            .collect())
    })
}

// Only these fixed service names and a canonical typed UUID can reach a
// storage selector. There is no interpolation of caller-supplied SQL/name.
fn selector(names: &BTreeSet<String>) -> Result<String> {
    let mut quoted = Vec::new();
    for name in names {
        if !matches!(
            name.as_str(),
            service::ROOT | service::VERSION | service::VERSIONS
        ) {
            canonical_uuid(name)?;
        }
        quoted.try_reserve(1)?;
        quoted.push(format!("'{name}'"));
    }
    ensure!(!quoted.is_empty(), "empty separator row selection");
    Ok(quoted.join(","))
}

fn pg_text(row: &[Option<Vec<u8>>], column: usize) -> Result<&str> {
    Ok(std::str::from_utf8(
        row.get(column)
            .and_then(Option::as_deref)
            .context("missing PostgreSQL metadata field")?,
    )?)
}
fn pg_query(
    connection: &mut PgConnection,
    sql: &str,
    each: &mut dyn FnMut(Vec<Option<Vec<u8>>>) -> Result<()>,
) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "PostgreSQL separator read has no held snapshot"
    );
    connection.query(sql, each)?;
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "PostgreSQL separator snapshot lost during read"
    );
    Ok(())
}
fn pg_header(row: &[Option<Vec<u8>>]) -> Result<Header> {
    Ok(Header {
        name: pg_text(row, 0)?.into(),
        number: pg_text(row, 1)?.parse()?,
        total: pg_text(row, 2)?.parse()?,
        attributes: pg_text(row, 3)?.parse()?,
    })
}
fn pg_scalar(connection: &mut PgConnection, query: &str) -> Result<String> {
    let mut scalar = None;
    pg_query(connection, query, &mut |row| {
        ensure!(
            row.len() == 1 && scalar.is_none(),
            "invalid PostgreSQL separator metadata scalar"
        );
        scalar = Some(pg_text(&row, 0)?.to_owned());
        Ok(())
    })?;
    scalar.context("missing PostgreSQL separator metadata scalar")
}
fn pg_protect(connection: &mut PgConnection) -> Result<()> {
    pg_query(
        connection,
        "SET LOCAL search_path=pg_catalog,public",
        &mut |_| Ok(()),
    )?;
    pg_query(
        connection,
        "LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE NOWAIT",
        &mut |_| Ok(()),
    )?;
    ensure!(
        pg_scalar(
            connection,
            "SELECT (count(*)=2 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_inherits WHERE inhparent IN ('public.config'::regclass,'public.configsave'::regclass) OR inhrelid IN ('public.config'::regclass,'public.configsave'::regclass)))::int FROM pg_catalog.pg_class WHERE oid IN ('public.config'::regclass,'public.configsave'::regclass) AND relkind='r' AND NOT relrowsecurity AND NOT relforcerowsecurity"
        )?.parse::<i32>()? == 1,
        "separator inventory requires ordinary unfiltered PostgreSQL configuration relations"
    );
    let mut seen = BTreeSet::new();
    pg_query(
        connection,
        "SELECT c.relname::text,a.attnum,a.attname::text,n.nspname::text,t.typname::text,a.atttypmod,CASE WHEN a.attnotnull AND NOT a.attisdropped AND a.attgenerated='' AND a.attidentity='' THEN 1 ELSE 0 END FROM pg_catalog.pg_class c JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid JOIN pg_catalog.pg_type t ON t.oid=a.atttypid JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE c.oid IN ('public.config'::regclass,'public.configsave'::regclass) AND a.attnum>0",
        &mut |row| {
            ensure!(row.len() == 7, "invalid PostgreSQL Config catalog result");
            let table = pg_text(&row, 0)?;
            let ordinal: usize = pg_text(&row, 1)?.parse()?;
            ensure!(
                Layout::MAIN_POSTGRES_TABLES.contains(&table)
                    && seen.insert((table.to_owned(), ordinal)),
                "ambiguous PostgreSQL Config catalog"
            );
            let expected = ordinal
                .checked_sub(1)
                .and_then(|index| Layout::POSTGRES_STORAGE_COLUMNS.get(index));
            ensure!(
                expected
                    == Some(&(
                        pg_text(&row, 2)?,
                        pg_text(&row, 3)?,
                        pg_text(&row, 4)?,
                        pg_text(&row, 5)?.parse::<i64>()?
                    ))
                    && pg_text(&row, 6)?.parse::<i32>()? == 1,
                "unclassified PostgreSQL Config column"
            );
            Ok(())
        },
    )?;
    ensure!(
        seen.len() == 2 * Layout::POSTGRES_STORAGE_COLUMNS.len(),
        "incomplete PostgreSQL Config catalog"
    );
    Ok(())
}

fn pg_read(connection: &mut PgConnection) -> Result<Vec<String>> {
    pg_protect(connection)?;
    let saved = pg_scalar(connection, "SELECT count(*) FROM ONLY public.configsave")?.parse()?;
    let mut active = Vec::new();
    pg_query(
        connection,
        "SELECT filename::text,partno,datasize,attributes FROM ONLY public.config",
        &mut |row| {
            crate::cancel::check()?;
            ensure!(row.len() == 4, "invalid PostgreSQL Config header row");
            active.try_reserve(1)?;
            active.push(pg_header(&row)?);
            Ok(())
        },
    )?;
    collect_names(active, saved, |names| {
        let mut rows = Vec::new();
        pg_query(
            connection,
            &format!(
                "SELECT filename::text,partno,datasize,attributes,encode(binarydata,'hex') FROM ONLY public.config WHERE filename::text COLLATE \"C\" IN ({})",
                selector(names)?
            ),
            &mut |row| {
                crate::cancel::check()?;
                ensure!(row.len() == 5, "invalid PostgreSQL selected metadata part");
                rows.try_reserve(1)?;
                rows.push((
                    pg_header(&row)?,
                    decode_bytea(pg_text(&row, 4)?.as_bytes())?,
                ));
                Ok(())
            },
        )?;
        Ok(rows)
    })
}

fn pg(target: &PgTarget) -> Result<Vec<String>> {
    PgClient::new(target.clone()).with_session(|connection| {
        ensure!(
            connection.transaction_status() == Some(TransactionStatus::Idle),
            "PostgreSQL separator session is not idle"
        );
        let result = (|| {
            let tags = connection.query_with_tags(
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
                &mut |_| Ok(()),
            )?;
            ensure!(
                TransactionCommand::Begin.completed(&tags)
                    && connection.transaction_status() == Some(TransactionStatus::InTransaction),
                "PostgreSQL separator snapshot not established"
            );
            let names = pg_read(connection)?;
            crate::cancel::check()?;
            ensure!(
                connection.transaction_status() == Some(TransactionStatus::InTransaction),
                "PostgreSQL separator snapshot lost"
            );
            let tags = connection.query_with_tags("COMMIT", &mut |_| Ok(()))?;
            ensure!(
                TransactionCommand::Commit.completed(&tags)
                    && connection.transaction_status() == Some(TransactionStatus::Idle),
                "PostgreSQL separator snapshot completion not confirmed"
            );
            Ok(names)
        })();
        if result.is_err() && connection.transaction_status() != Some(TransactionStatus::Idle) {
            let tags = connection.query_with_tags("ROLLBACK", &mut |_| Ok(()))?;
            ensure!(
                TransactionCommand::Rollback.completed(&tags)
                    && connection.transaction_status() == Some(TransactionStatus::Idle),
                "PostgreSQL separator rollback not confirmed"
            );
        }
        result
    })
}

fn ms_header(row: &crate::sql::SqlRow) -> Result<Header> {
    Ok(Header {
        name: row.text(0)?.into(),
        number: u32::try_from(row.i64(1)?)?,
        total: u64::try_from(row.i64(2)?)?,
        attributes: u32::try_from(row.i64(3)?)?,
    })
}
fn ms_layout(session: &mut dyn SqlSession) -> Result<()> {
    let mut seen = BTreeSet::new();
    session.read_rows("SELECT t.name,c.column_id,c.name,ty.name,CONVERT(bigint,c.max_length),CONVERT(bigint,c.precision),CONVERT(bigint,c.scale),CASE WHEN c.is_nullable=0 AND c.is_computed=0 AND c.is_identity=0 AND c.is_sparse=0 AND c.is_column_set=0 AND c.is_rowguidcol=0 AND c.is_hidden=0 AND c.is_filestream=0 AND c.generated_always_type=0 AND c.user_type_id=c.system_type_id AND ty.is_user_defined=0 THEN 1 ELSE 0 END FROM sys.tables t JOIN sys.columns c ON c.object_id=t.object_id JOIN sys.types ty ON ty.user_type_id=c.user_type_id WHERE t.object_id IN (OBJECT_ID(N'dbo.Config',N'U'),OBJECT_ID(N'dbo.ConfigSave',N'U'))", &[], &mut |row| {
        ensure!(row.values.len() == 8, "invalid SQL Server Config catalog result");
        let table = row.text(0)?;
        let ordinal = usize::try_from(row.i64(1)?)?;
        ensure!(Layout::MAIN_MSSQL_TABLES.contains(&table) && seen.insert((table.to_owned(),ordinal)), "ambiguous SQL Server Config catalog");
        let expected = ordinal.checked_sub(1).and_then(|i| Layout::MSSQL_STORAGE_COLUMNS.get(i)).context("extra SQL Server Config column")?;
        ensure!(expected == &(row.text(2)?, row.text(3)?, row.i64(4)?, row.i64(5)?, row.i64(6)?)
            && row.i64(7)? == 1, "unclassified SQL Server Config column");
        Ok(())
    })?;
    ensure!(
        seen.len() == 2 * Layout::MSSQL_STORAGE_COLUMNS.len(),
        "incomplete SQL Server Config catalog"
    );
    Ok(())
}
fn ms_read(session: &mut dyn SqlSession) -> Result<Vec<String>> {
    ms_layout(session)?;
    let saved = session.query_rows("SELECT COUNT_BIG(*) FROM dbo.ConfigSave", &[])?;
    let [saved] = saved.as_slice() else {
        bail!("invalid ConfigSave census");
    };
    ensure!(saved.values.len() == 1, "invalid ConfigSave census width");
    let saved = usize::try_from(saved.i64(0)?)?;
    let mut active = Vec::new();
    session.read_rows("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(bigint,Attributes) FROM dbo.Config", &[], &mut |row| {
        crate::cancel::check()?;
        ensure!(row.values.len() == 4, "invalid SQL Server Config header row");
        active.try_reserve(1)?;
        active.push(ms_header(&row)?);
        Ok(())
    })?;
    collect_names(active, saved, |names| {
        let mut rows = Vec::new();
        session.read_rows(&format!("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(bigint,Attributes),CONVERT(varbinary(max),BinaryData) FROM dbo.Config WHERE FileName COLLATE Latin1_General_100_BIN2 IN ({})", selector(names)?), &[], &mut |row| {
            crate::cancel::check()?;
            ensure!(row.values.len() == 5, "invalid SQL Server selected separator metadata part");
            rows.try_reserve(1)?;
            rows.push((ms_header(&row)?,row.binary(4)?.to_vec()));
            Ok(())
        })?;
        Ok(rows)
    })
}

fn ms_work(database: &str) -> Result<String> {
    let database = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    Ok(format!(
        "USE {database}; SET XACT_ABORT ON; SET NOCOUNT ON; SET LOCK_TIMEOUT 0; BEGIN TRANSACTION;\n\
        IF OBJECT_ID(N'dbo.Config',N'U') IS NULL OR OBJECT_ID(N'dbo.ConfigSave',N'U') IS NULL THROW 57340,'missing ordinary main configuration tables',1;\n\
        IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') AND ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)<>1) THROW 57342,'separator inventory requires complete database metadata and security visibility',1;\n\
        DECLARE @active bigint,@saved bigint; SELECT @active=COUNT_BIG(*) FROM dbo.Config WITH(TABLOCK,HOLDLOCK); SELECT @saved=COUNT_BIG(*) FROM dbo.ConfigSave WITH(TABLOCK,HOLDLOCK);\n\
        IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL EXEC(N'IF EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.security_policies s ON s.object_id=p.object_id WHERE s.is_enabled=1 AND p.target_object_id IN (OBJECT_ID(N''dbo.Config''),OBJECT_ID(N''dbo.ConfigSave''))) THROW 57342,''unclassified configuration row-level security'',1;');"
    ))
}
fn mssql(sql: &SqlExec, database: &str) -> Result<Vec<String>> {
    let client = sql
        .client()
        .context("separator inventory requires the built-in SQL Server client")?;
    let work = ms_work(database)?;
    let mut result = None;
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
        result = Some(ms_read(session)?);
        crate::cancel::check()?;
        Ok(())
    })?;
    result.context("SQL Server separator snapshot not captured")
}

/// No backend reads business tables, separator values, user/session records,
/// or publishes a partial roster before the held snapshot completes.
pub fn list(
    sql: &SqlExec,
    database: &str,
    file_path: Option<&Path>,
    postgres: Option<&PgTarget>,
) -> Result<Vec<String>> {
    if let Some(path) = file_path {
        file(path)
    } else if let Some(target) = postgres {
        pg(target)
    } else {
        mssql(sql, database)
    }
}

#[cfg(test)]
mod tests;
