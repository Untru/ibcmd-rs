//! Same-snapshot ordinary relation readers for active CFE capture.
use super::{
    ActiveArchive, CasPart, Version, all_digests, read_archive, require_no_dynamic,
    require_settled_extension_schema, require_settled_schema, selected_digest,
};
use crate::{
    dropin::{
        extension_query::{
            ClientReadSession, mssql_inventory, pg_binary, pg_number, pg_text, postgres_inventory,
        },
        generation_id::with_mssql_active_extension_reader,
        parse::Common,
    },
    infobase::ConnectionConfig,
    mssql_dump::{PostgresMetadataReader, cas::CasHash, read_postgres_active_extension},
    sql::{SqlExec, SqlParam, SqlSession, postgres::PgTarget},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as L;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;
#[cfg(test)]
use crate::sql::SqlClient;

const MSSQL_STORAGE: &[&str] = &[
    "Config",
    "ConfigSave",
    "ConfigCAS",
    "ConfigCASSave",
    "Params",
];
const PG_STORAGE: &[&str] = &[
    "config",
    "configsave",
    "configcas",
    "configcassave",
    "params",
];

pub(in crate::dropin) fn mssql_layout(client: &mut dyn SqlSession) -> Result<()> {
    let relations = MSSQL_STORAGE
        .iter()
        .map(|name| format!("OBJECT_ID(N'dbo.{name}',N'U')"))
        .collect::<Vec<_>>()
        .join(",");
    let query = format!(
        "SELECT OBJECT_NAME(c.object_id),CONVERT(bigint,c.column_id),c.name,t.name,CONVERT(bigint,c.max_length),CONVERT(bigint,c.precision),CONVERT(bigint,c.scale),CONVERT(bigint,CASE WHEN c.is_nullable=0 AND c.is_computed=0 AND c.is_identity=0 AND c.is_sparse=0 AND c.is_column_set=0 AND c.is_rowguidcol=0 AND c.is_hidden=0 AND c.is_filestream=0 AND c.generated_always_type=0 AND c.user_type_id=c.system_type_id AND t.is_user_defined=0 THEN 1 ELSE 0 END) FROM sys.columns c JOIN sys.types t ON t.user_type_id=c.user_type_id WHERE c.object_id IN ({relations})"
    );
    let mut seen = BTreeSet::new();
    client.read_rows(&query, &[], &mut |row| {
        ensure!(row.values.len() == 8, "invalid MSSQL CAS multipart catalog");
        let table = row.text(0)?;
        let ordinal = usize::try_from(row.i64(1)?)?;
        let expected = ordinal
            .checked_sub(1)
            .and_then(|index| L::MSSQL_STORAGE_COLUMNS.get(index));
        ensure!(
            MSSQL_STORAGE.contains(&table) && seen.insert((table.to_owned(), ordinal)),
            "unclassified MSSQL CAS multipart relation"
        );
        ensure!(
            expected
                == Some(&(
                    row.text(2)?,
                    row.text(3)?,
                    row.i64(4)?,
                    row.i64(5)?,
                    row.i64(6)?
                ))
                && row.i64(7)? == 1,
            "unclassified MSSQL CAS multipart column {table}/{ordinal}"
        );
        Ok(())
    })?;
    ensure!(
        seen.len() == MSSQL_STORAGE.len() * L::MSSQL_STORAGE_COLUMNS.len(),
        "incomplete MSSQL CAS multipart catalog"
    );
    Ok(())
}

pub(in crate::dropin) fn pg_layout(reader: &mut PostgresMetadataReader<'_>) -> Result<()> {
    let relations = PG_STORAGE
        .iter()
        .map(|name| format!("'public.{name}'::regclass"))
        .collect::<Vec<_>>()
        .join(",");
    let query = format!(
        "SELECT c.relname::text,a.attnum,a.attname::text,n.nspname::text,t.typname::text,a.atttypmod,CASE WHEN a.attnotnull AND NOT a.attisdropped AND a.attgenerated='' AND a.attidentity='' THEN 1 ELSE 0 END FROM pg_catalog.pg_class c JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid JOIN pg_catalog.pg_type t ON t.oid=a.atttypid JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE c.oid IN ({relations}) AND a.attnum>0"
    );
    let mut seen = BTreeSet::new();
    reader.select(&query, &mut |row| {
        ensure!(row.len() == 7, "invalid PostgreSQL CAS multipart catalog");
        let table = pg_text(&row, 0)?;
        let ordinal = usize::try_from(pg_number(&row, 1)?)?;
        let expected = ordinal
            .checked_sub(1)
            .and_then(|index| L::POSTGRES_STORAGE_COLUMNS.get(index));
        ensure!(
            PG_STORAGE.contains(&table) && seen.insert((table.to_owned(), ordinal)),
            "unclassified PostgreSQL CAS multipart relation"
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
            "unclassified PostgreSQL CAS multipart column {table}/{ordinal}"
        );
        Ok(())
    })?;
    ensure!(
        seen.len() == PG_STORAGE.len() * L::POSTGRES_STORAGE_COLUMNS.len(),
        "incomplete PostgreSQL CAS multipart catalog"
    );
    Ok(())
}

pub(in crate::dropin) fn mssql_settled(
    client: &mut dyn SqlSession,
    counts: &BTreeMap<&'static str, u64>,
) -> Result<()> {
    mssql_settled_state(client, counts, false, false)
}

pub(in crate::dropin) fn mssql_settled_for_activation(
    client: &mut dyn SqlSession,
    counts: &BTreeMap<&'static str, u64>,
) -> Result<()> {
    mssql_settled_state(client, counts, true, false)
}

fn mssql_settled_for_read(
    client: &mut dyn SqlSession,
    counts: &BTreeMap<&'static str, u64>,
) -> Result<()> {
    mssql_settled_state(client, counts, false, true)
}

fn mssql_settled_state(
    client: &mut dyn SqlSession,
    counts: &BTreeMap<&'static str, u64>,
    allow_prepared_extension: bool,
    allow_settled_extension_data: bool,
) -> Result<()> {
    for table in [
        "ConfigSave",
        "ConfigCASSave",
        "_ExtensionsInfoNGS",
        "_ExtensionsRestruct",
        "_ExtensionsRestructNGS",
    ] {
        if allow_prepared_extension && table == "ConfigCASSave" {
            continue;
        }
        if allow_settled_extension_data
            && matches!(table, "_ExtensionsRestruct" | "_ExtensionsRestructNGS")
        {
            continue;
        }
        ensure!(
            counts.get(table) == Some(&0),
            "prepared or unfinished extension/main state"
        );
    }
    for table in ["Config", "Params"] {
        let mut count = 0u64;
        client.read_rows(
            &format!(
                "SELECT CONVERT(nvarchar(max),FileName) FROM dbo.{table} OPTION (EXPAND VIEWS)"
            ),
            &[],
            &mut |row| {
                crate::cancel::check()?;
                ensure!(row.values.len() == 1, "invalid metadata name receipt");
                require_no_dynamic(row.text(0)?)?;
                count = count
                    .checked_add(1)
                    .context("metadata row count overflow")?;
                Ok(())
            },
        )?;
        ensure!(
            counts.get(table) == Some(&count),
            "metadata census differs from held count"
        );
    }
    let schema_count = counts.get("SchemaStorage").copied();
    ensure!(
        counts.get("DBSchema") == Some(&1)
            && (schema_count == Some(1)
                || (allow_settled_extension_data && schema_count == Some(2))),
        "unclassified schema storage count"
    );
    let published = client.query_rows(
        "SELECT CONVERT(varbinary(max),SerializedData) FROM dbo.DBSchema OPTION (EXPAND VIEWS)",
        &[],
    )?;
    let [published] = published.as_slice() else {
        bail!("missing published schema");
    };
    let states = client.query_rows("SELECT CONVERT(bigint,SchemaID),CONVERT(bigint,Status),CONVERT(varbinary(max),CurrentSchema),CONVERT(varbinary(max),NewGenCreated),CONVERT(varbinary(max),NewGenDropped) FROM dbo.SchemaStorage OPTION (EXPAND VIEWS)", &[])?;
    ensure!(
        published.values.len() == 1 && u64::try_from(states.len())? == schema_count.unwrap_or(0),
        "unclassified schema generation count"
    );
    let mut main_checked = false;
    let mut ext_checked = false;
    for state in &states {
        ensure!(
            state.values.len() == 5,
            "unclassified schema generation receipt"
        );
        let id = state.i64(0)?;
        if id == 0 && !main_checked {
            require_settled_schema(
                id,
                state.i64(1)?,
                state.binary(2)?,
                state.binary(3)?,
                state.binary(4)?,
                published.binary(0)?,
            )?;
            main_checked = true;
        } else if allow_settled_extension_data && id == 1 && !ext_checked {
            require_settled_extension_schema(
                id,
                state.i64(1)?,
                state.binary(2)?,
                state.binary(3)?,
                state.binary(4)?,
            )?;
            ext_checked = true;
        } else {
            bail!("unclassified schema generation count");
        }
    }
    ensure!(main_checked, "missing main schema generation");
    Ok(())
}

fn pg_count(reader: &mut PostgresMetadataReader<'_>, query: &str) -> Result<u64> {
    let mut count = None;
    reader.select(query, &mut |row| {
        ensure!(
            count.is_none() && row.len() == 1,
            "invalid PostgreSQL count receipt"
        );
        count = Some(u64::try_from(pg_number(&row, 0)?)?);
        Ok(())
    })?;
    count.context("missing PostgreSQL count receipt")
}

pub(in crate::dropin) fn pg_settled(reader: &mut PostgresMetadataReader<'_>) -> Result<()> {
    pg_settled_state(reader, false)
}

pub(in crate::dropin) fn pg_settled_for_activation(
    reader: &mut PostgresMetadataReader<'_>,
) -> Result<()> {
    pg_settled_state(reader, true)
}

fn pg_settled_state(
    reader: &mut PostgresMetadataReader<'_>,
    read_extension_stage: bool,
) -> Result<()> {
    for table in [
        "configsave",
        "configcassave",
        "_extensionsinfongs",
        "_extensionsrestruct",
        "_extensionsrestructngs",
        "_yearoffset",
    ] {
        if read_extension_stage && table == "configcassave" {
            continue;
        }
        ensure!(
            pg_count(reader, &format!("SELECT count(*) FROM ONLY public.{table}"))? == 0,
            "prepared or unfinished extension/main state"
        );
    }
    for table in ["config", "params"] {
        reader.select(
            &format!("SELECT filename::text FROM ONLY public.{table}"),
            &mut |row| {
                ensure!(row.len() == 1, "invalid metadata name receipt");
                require_no_dynamic(pg_text(&row, 0)?)
            },
        )?;
    }
    let mut published = None;
    reader.select(
        "SELECT encode(serializeddata,'hex') FROM ONLY public.dbschema",
        &mut |row| {
            ensure!(
                published.is_none() && row.len() == 1,
                "unclassified published schema count"
            );
            published = Some(pg_binary(&row, 0)?);
            Ok(())
        },
    )?;
    let published = published.context("missing published schema")?;
    let mut seen = false;
    reader.select("SELECT schemaid::bigint,status::bigint,encode(currentschema,'hex'),encode(newgencreated,'hex'),encode(newgendropped,'hex') FROM ONLY public.schemastorage",&mut |row|{
        ensure!(!seen && row.len()==5,"unclassified schema generation census");
        require_settled_schema(pg_number(&row,0)?,pg_number(&row,1)?,&pg_binary(&row,2)?,&pg_binary(&row,3)?,&pg_binary(&row,4)?,&published)?;
        seen=true;
        Ok(())
    })?;
    ensure!(seen, "missing schema generation");
    Ok(())
}

pub(in crate::dropin) fn mssql_parts(
    client: &mut dyn SqlSession,
    hash: CasHash,
    total_rows: u64,
) -> Result<Vec<CasPart>> {
    let name = hash.to_hex();
    let census = client.query_rows(
        "SELECT COUNT_BIG(*) FROM dbo.ConfigCAS WHERE LOWER(FileName)=@P1 OPTION (EXPAND VIEWS)",
        &[SqlParam::Text(&name)],
    )?;
    let [census] = census.as_slice() else {
        bail!("invalid CAS count receipt");
    };
    ensure!(census.values.len() == 1, "invalid CAS count receipt width");
    let count = u64::try_from(census.i64(0)?)?;
    ensure!(
        count <= total_rows,
        "CAS count differs from locked table census"
    );
    let count = usize::try_from(count)?;
    let mut parts = Vec::new();
    parts.try_reserve_exact(count)?;
    client.read_rows("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(bigint,Attributes),CONVERT(bigint,DATALENGTH(BinaryData)),CONVERT(varbinary(max),BinaryData) FROM dbo.ConfigCAS WHERE LOWER(FileName)=@P1 ORDER BY PartNo OPTION (EXPAND VIEWS)",&[SqlParam::Text(&name)],&mut |row|{
        crate::cancel::check()?;
        ensure!(row.values.len()==6 && parts.len()<count,"invalid CAS selected part census");
        let source=row.binary(5)?;
        ensure!(u64::try_from(row.i64(4)?)?==u64::try_from(source.len())?,"truncated selected CAS payload");
        let mut bytes=Vec::new();
        bytes.try_reserve_exact(source.len())?;
        for chunk in source.chunks(8192) {
            crate::cancel::check()?;
            bytes.extend_from_slice(chunk);
        }
        parts.push(CasPart {name:row.text(0)?.to_owned(),part:u32::try_from(row.i64(1)?)?,total:u64::try_from(row.i64(2)?)?,attributes:u32::try_from(row.i64(3)?)?,bytes});
        Ok(())
    })?;
    ensure!(parts.len() == count, "incomplete selected CAS count");
    Ok(parts)
}

pub(in crate::dropin) fn pg_parts(
    reader: &mut PostgresMetadataReader<'_>,
    hash: CasHash,
) -> Result<Vec<CasPart>> {
    // Hash is a checked 40-character lowercase hexadecimal address, not
    // caller-supplied SQL or an arbitrary object identifier.
    let name = hash.to_hex();
    let count = usize::try_from(pg_count(
        reader,
        &format!("SELECT count(*) FROM ONLY public.configcas WHERE lower(filename::text)='{name}'"),
    )?)?;
    let mut parts = Vec::new();
    parts.try_reserve_exact(count)?;
    reader.select(&format!("SELECT filename::text,partno::bigint,datasize::bigint,attributes::bigint,octet_length(binarydata)::bigint,encode(binarydata,'hex') FROM ONLY public.configcas WHERE lower(filename::text)='{name}' ORDER BY partno"),&mut |row|{
        ensure!(row.len()==6 && parts.len()<count,"invalid CAS selected part census");
        let bytes=pg_binary(&row,5)?;
        ensure!(u64::try_from(pg_number(&row,4)?)?==u64::try_from(bytes.len())?,"truncated selected CAS payload");
        parts.push(CasPart{name:pg_text(&row,0)?.to_owned(),part:u32::try_from(pg_number(&row,1)?)?,total:u64::try_from(pg_number(&row,2)?)?,attributes:u32::try_from(pg_number(&row,3)?)?,bytes});
        Ok(())
    })?;
    ensure!(parts.len() == count, "incomplete selected CAS count");
    Ok(parts)
}

pub(super) fn capture_pg(
    target: &PgTarget,
    name: &str,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    read_postgres_active_extension(target, |reader| read_pg(reader, name, requested))
}

fn read_pg(
    reader: &mut PostgresMetadataReader<'_>,
    name: &str,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    pg_layout(reader)?;
    pg_settled(reader)?;
    let root = selected_digest(&postgres_inventory(reader)?, name)?;
    read_archive(root, requested, |hashes| {
        hashes
            .iter()
            .map(|&hash| Ok((hash, pg_parts(reader, hash)?)))
            .collect()
    })
}

pub(super) fn capture_pg_export(
    target: &PgTarget,
    name: &str,
    requested: Option<Version>,
) -> Result<(
    ActiveArchive,
    crate::mssql_dump::extension::BaseIndexProvider,
)> {
    read_postgres_active_extension(target, |reader| {
        let archive = read_pg(reader, name, requested)?;
        let base = reader.extension_base_provider()?;
        Ok((archive, base))
    })
}

pub(super) fn capture_pg_bundle(
    target: &PgTarget,
    requested: Option<Version>,
    writer: &mut crate::dropin::extension_bundle::BundleWriter,
) -> Result<()> {
    read_postgres_active_extension(target, |reader| {
        pg_layout(reader)?;
        pg_settled(reader)?;
        let roots = all_digests(&postgres_inventory(reader)?)?;
        writer.register_names(roots.iter().map(|(name, _)| name.as_str()))?;
        if roots.is_empty() {
            return Ok(());
        }
        let base = reader.extension_base_provider()?;
        for (name, root) in roots {
            crate::cancel::check()?;
            let archive = read_archive(root, requested, |hashes| {
                hashes
                    .iter()
                    .map(|&hash| Ok((hash, pg_parts(reader, hash)?)))
                    .collect()
            })?;
            writer.write_archive(&name, archive, base.clone(), "storage:postgres-configcas")?;
        }
        Ok(())
    })
}

fn read_mssql(
    sql: &SqlExec,
    counts: &BTreeMap<&'static str, u64>,
    name: &str,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    let client = sql
        .client()
        .context("active CFE save requires a held own MSSQL reader")?;
    let mut reader = ClientReadSession(client);
    mssql_layout(&mut reader)?;
    mssql_settled_for_read(&mut reader, counts)?;
    let root = selected_digest(
        &mssql_inventory(sql, counts["_ExtensionsInfo"], counts["_ExtensionsInfoNGS"])?,
        name,
    )?;
    read_archive(root, requested, |hashes| {
        hashes
            .iter()
            .map(|&hash| Ok((hash, mssql_parts(&mut reader, hash, counts["ConfigCAS"])?)))
            .collect()
    })
}

pub(super) fn capture_mssql(
    common: &Common,
    config: &ConnectionConfig,
    name: &str,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    with_mssql_active_extension_reader(common, config, |sql, counts| {
        read_mssql(sql, counts, name, requested)
    })
}

fn read_mssql_bundle(
    sql: &SqlExec,
    counts: &BTreeMap<&'static str, u64>,
    requested: Option<Version>,
    writer: &mut crate::dropin::extension_bundle::BundleWriter,
) -> Result<()> {
    let client = sql
        .client()
        .context("extension bundle requires a held own MSSQL reader")?;
    let mut reader = ClientReadSession(client);
    mssql_layout(&mut reader)?;
    mssql_settled_for_read(&mut reader, counts)?;
    let roots = all_digests(&mssql_inventory(
        sql,
        counts["_ExtensionsInfo"],
        counts["_ExtensionsInfoNGS"],
    )?)?;
    writer.register_names(roots.iter().map(|(name, _)| name.as_str()))?;
    if roots.is_empty() {
        return Ok(());
    }
    let base =
        crate::mssql_dump::extension::mssql_active_extension_base_provider(sql, counts["Config"])?;
    for (name, root) in roots {
        crate::cancel::check()?;
        let archive = read_archive(root, requested, |hashes| {
            hashes
                .iter()
                .map(|&hash| Ok((hash, mssql_parts(&mut reader, hash, counts["ConfigCAS"])?)))
                .collect()
        })?;
        writer.write_archive(&name, archive, base.clone(), "storage:mssql-configcas")?;
    }
    Ok(())
}

pub(super) fn capture_mssql_bundle(
    common: &Common,
    config: &ConnectionConfig,
    requested: Option<Version>,
    writer: &mut crate::dropin::extension_bundle::BundleWriter,
) -> Result<()> {
    with_mssql_active_extension_reader(common, config, |sql, counts| {
        read_mssql_bundle(sql, counts, requested, writer)
    })
}
