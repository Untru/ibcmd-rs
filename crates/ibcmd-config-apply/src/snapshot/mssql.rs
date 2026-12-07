//! SQL Server snapshot reader and exact transactional preimage assertion.
//! These do not apply a configuration or synthesize a previous generation.

use std::fmt::Write as _;

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

use crate::mssql_config_apply::model::{hex_upper, quote_ident, quote_string};
use crate::sql::{Dbms, SqlClient, SqlRow, SqlSession};

use super::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp};

/// Exact ordinary ConfigSave DDL independently retained in
/// docs/apply/evidence/native-create-8.3.27/ddl-ru_RU.sql. Used under a whole
/// held physical preimage guard before deletion/replacement.
/// No view/permission changes or persistent callbacks are admitted.
pub const CONFIGSAVE_LAYOUT_GUARD_SQL: &str = r#"
IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1
  THROW 57340,'reset requires visible storage definitions',1;
DECLARE @core TABLE(Id int PRIMARY KEY);
INSERT INTO @core SELECT t.object_id FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id
  WHERE s.name=N'dbo' AND t.name IN(N'Config',N'ConfigSave',N'Params',N'Files',N'DBSchema',N'SchemaStorage')
    AND t.is_ms_shipped=0 AND t.is_memory_optimized=0 AND t.is_external=0 AND t.is_remote_data_archive_enabled=0;
IF (SELECT COUNT_BIG(*) FROM @core)<>6
  THROW 57340,'reset requires ordinary core storage tables',1;
IF EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id IN(SELECT Id FROM @core))
 OR EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id IN(SELECT Id FROM @core) AND is_masked=1)
  THROW 57340,'reset requires complete unfiltered storage visibility',1;
DECLARE @saved int=OBJECT_ID(N'dbo.ConfigSave',N'U');
IF @saved IS NULL THROW 57340,'reset lacks ConfigSave',1;
DECLARE @expected TABLE(Line nvarchar(256) COLLATE Latin1_General_100_BIN2 NOT NULL);
INSERT INTO @expected VALUES
 (N'1|FileName|nvarchar|256|0|0'),
 (N'2|Creation|datetime2|6|19|0'),
 (N'3|Modified|datetime2|6|19|0'),
 (N'4|Attributes|smallint|2|5|0'),
 (N'5|DataSize|bigint|8|19|0'),
 (N'6|BinaryData|varbinary|-1|0|0'),
 (N'7|PartNo|int|4|10|0');
DECLARE @actual TABLE(Line nvarchar(256) COLLATE Latin1_General_100_BIN2 NOT NULL);
INSERT INTO @actual
 SELECT CONCAT(c.column_id,N'|',c.name,N'|',TYPE_NAME(c.user_type_id),N'|',c.max_length,N'|',c.precision,N'|',c.scale)
 FROM sys.columns c WHERE c.object_id=@saved AND c.is_nullable=0 AND c.is_identity=0 AND c.is_computed=0
   AND c.is_sparse=0 AND c.is_column_set=0 AND c.is_filestream=0 AND c.is_hidden=0
   AND c.is_rowguidcol=0 AND c.generated_always_type=0 AND c.default_object_id=0 AND c.system_type_id=c.user_type_id;
IF (SELECT COUNT_BIG(*) FROM sys.columns WHERE object_id=@saved)<>7
 OR (SELECT COUNT_BIG(*) FROM @actual)<>7
 OR EXISTS(SELECT Line FROM @actual EXCEPT SELECT Line FROM @expected)
 OR EXISTS(SELECT Line FROM @expected EXCEPT SELECT Line FROM @actual)
 THROW 57340,'reset requires the measured ConfigSave column layout',1;
DECLARE @index int;
SELECT @index=index_id FROM sys.indexes WHERE object_id=@saved AND type=1 AND is_unique=1 AND is_primary_key=1
   AND is_disabled=0 AND is_hypothetical=0 AND has_filter=0;
IF @index IS NULL OR (SELECT COUNT_BIG(*) FROM sys.indexes WHERE object_id=@saved AND index_id>0)<>1
 OR (SELECT COUNT_BIG(*) FROM sys.index_columns WHERE object_id=@saved AND index_id=@index)<>2
 OR NOT EXISTS(SELECT 1 FROM sys.index_columns k JOIN sys.columns c ON c.object_id=k.object_id AND c.column_id=k.column_id
   WHERE k.object_id=@saved AND k.index_id=@index AND k.key_ordinal=1 AND c.name=N'FileName' AND k.is_descending_key=0 AND k.is_included_column=0)
 OR NOT EXISTS(SELECT 1 FROM sys.index_columns k JOIN sys.columns c ON c.object_id=k.object_id AND c.column_id=k.column_id
   WHERE k.object_id=@saved AND k.index_id=@index AND k.key_ordinal=2 AND c.name=N'PartNo' AND k.is_descending_key=0 AND k.is_included_column=0)
 THROW 57340,'reset requires the measured ConfigSave key layout',1;
IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=@saved AND is_disabled=0)
 OR EXISTS(SELECT 1 FROM sys.foreign_keys WHERE is_disabled=0 AND (referenced_object_id=@saved OR parent_object_id=@saved))
 OR EXISTS(SELECT 1 FROM sys.tables WHERE object_id=@saved AND (temporal_type<>0 OR is_tracked_by_cdc=1
   OR is_memory_optimized=1 OR is_filetable=1 OR is_replicated=1 OR is_merge_published=1 OR is_sync_tran_subscribed=1))
 OR EXISTS(SELECT 1 FROM sys.change_tracking_tables WHERE object_id=@saved)
 THROW 57341,'reset refuses unclassified ConfigSave deletion side effects',1;
"#;

fn decode_row(mut row: SqlRow) -> Result<StoredRow> {
    ensure!(
        row.values.len() == 8,
        "configuration snapshot row needs eight columns"
    );
    Ok(StoredRow {
        name: row.take_text(0)?,
        part: u32::try_from(row.i64(1)?).context("invalid PartNo")?,
        creation: StoredTimestamp::SqlServer(row.take_text(2)?),
        modified: StoredTimestamp::SqlServer(row.take_text(3)?),
        // The SQL column is signed smallint, the File attribute field is
        // unsigned. Retain the sixteen physical bits rather than rejecting
        // a set high bit or extending its sign to the portable value.
        attributes: u32::from(u16::from_le_bytes(
            i16::try_from(row.i64(4)?)?.to_le_bytes(),
        )),
        data_size: u64::try_from(row.i64(5)?).context("negative DataSize")?,
        bytes: row.take_binary(6)?,
    })
}

/// Read preimages only. They must be checked again under the executor's
/// transaction locks: a sequence of reads is not itself an atomic snapshot.
pub fn read(client: &dyn SqlClient, database: &str) -> Result<ConfigurationSnapshot> {
    ensure!(
        client.dbms() == Dbms::SqlServer,
        "SQL Server snapshot needs a SQL Server client"
    );
    read_with(database, &mut |query, each| {
        client.read_rows(query, &[], each)
    })
}

/// The identical physical reader on an already held dedicated session.
/// A precommit observer never reopens a pool or acquires new state.
pub fn read_session(session: &mut dyn SqlSession, database: &str) -> Result<ConfigurationSnapshot> {
    read_with(database, &mut |query, each| {
        session.read_rows(&format!("{query} OPTION (EXPAND VIEWS)"), &[], each)
    })
}

type ReadRows<'a> = dyn FnMut(&str, &mut dyn FnMut(SqlRow) -> Result<()>) -> Result<()> + 'a;

fn read_with(database: &str, read: &mut ReadRows<'_>) -> Result<ConfigurationSnapshot> {
    let db = quote_ident(database)?;
    let mut rows = |table: &str| -> Result<Vec<StoredRow>> {
        let mut out = Vec::new();
        read(
            &format!("SELECT FileName, PartNo, CONVERT(varchar(33), Creation, 126), CONVERT(varchar(33), Modified, 126), Attributes, DataSize, BinaryData, DATALENGTH(BinaryData) FROM {db}.dbo.{table} ORDER BY FileName, PartNo"),
            &mut |row| {
                let length = usize::try_from(row.i64(7)?)?;
                let row = decode_row(row)?;
                ensure!(row.bytes.len() == length, "snapshot binary length differs from server");
                out.push(row);
                Ok(())
            },
        ).with_context(|| format!("snapshot of {table}"))?;
        Ok(out)
    };
    let active = rows("Config")?;
    let staged = rows("ConfigSave")?;
    let params = rows("Params")?;
    let files = rows("Files")?;
    let mut schemas = Vec::new();
    read(
        &format!("SELECT SerializedData FROM {db}.dbo.DBSchema"),
        &mut |mut row| {
            schemas.push(row.take_binary(0)?);
            Ok(())
        },
    )?;
    ensure!(schemas.len() == 1, "DBSchema must contain exactly one row");
    let mut schema_storage = Vec::new();
    read(
        &format!(
            "SELECT SchemaID, Status, CurrentSchema, NewGenCreated, NewGenDropped FROM {db}.dbo.SchemaStorage ORDER BY SchemaID"
        ),
        &mut |mut row| {
            schema_storage.push(SchemaState {
                id: row.i64(0)?,
                status: row.i64(1)?,
                current_schema: row.take_binary(2)?,
                new_generation_created: row.take_binary(3)?,
                new_generation_dropped: row.take_binary(4)?,
            });
            Ok(())
        },
    )?;
    Ok(ConfigurationSnapshot {
        active,
        staged,
        params,
        files,
        published_schema: schemas.remove(0),
        schema_storage,
    })
}

fn timestamp(value: &StoredTimestamp) -> Result<String> {
    let StoredTimestamp::SqlServer(value) = value else {
        anyhow::bail!("a SQL Server preimage needs SQL Server timestamp representations");
    };
    ensure!(
        !value.contains('\0') && value.len() <= 33,
        "invalid SQL Server timestamp preimage"
    );
    Ok(format!("N'{}'", quote_string(value)))
}

fn digest(bytes: &[u8]) -> String {
    format!("0x{}", hex_upper(&Sha256::digest(bytes)))
}

/// Assert all inputs before the executor publishes any mutation. Must run
/// inside its transaction and database; the asserted locks persist to its
/// commit/rollback. Only temporary tables are written here.
pub fn guard_sql(snapshot: &ConfigurationSnapshot) -> Result<String> {
    // Check duplicate/incomplete physical parts even when the caller only
    // wants a preimage assertion, rather than an apply admission decision.
    snapshot.fingerprint()?;
    let mut sql = String::from(
        "IF @@TRANCOUNT = 0 THROW 57304, 'snapshot guard requires a transaction', 1;\nDECLARE @ibcmd817_snapshot_count bigint;\n",
    );
    for (table, rows) in [
        ("Config", &snapshot.active),
        ("ConfigSave", &snapshot.staged),
        ("Params", &snapshot.params),
        ("Files", &snapshot.files),
    ] {
        // Bind the observed count to the lock on the actual base table.
        // A constant projection can be optimized away; EXPAND VIEWS keeps
        // the optimizer from substituting an otherwise equivalent view.
        locked_count(&mut sql, table, rows.len());
        if rows.is_empty() {
            continue;
        }
        let expected = format!("#ibcmd817_snapshot_{table}");
        writeln!(sql, "CREATE TABLE {expected} (FileName nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL, NameDigest binary(32) NOT NULL, PartNo int NOT NULL, Creation varchar(33) COLLATE Latin1_General_100_BIN2 NOT NULL, Modified varchar(33) COLLATE Latin1_General_100_BIN2 NOT NULL, Attributes smallint NOT NULL, DataSize bigint NOT NULL, ByteLength bigint NOT NULL, Digest binary(32) NOT NULL);").unwrap();
        // SQL Server accepts at most 1000 VALUES rows per INSERT; chunking
        // has no limit on the number of input rows or on their payloads.
        for chunk in rows.chunks(1000) {
            writeln!(sql, "INSERT INTO {expected} VALUES").unwrap();
            for (i, row) in chunk.iter().enumerate() {
                ensure!(
                    row.name.encode_utf16().count() <= 128,
                    "row name exceeds the SQL storage field"
                );
                let part = i32::try_from(row.part)?;
                let attributes = i16::from_le_bytes(u16::try_from(row.attributes)?.to_le_bytes());
                let size = i64::try_from(row.data_size)?;
                // Even binary SQL collations pad strings for comparisons.
                // Bind raw UTF-16 too, so a trailing-space name edit cannot
                // compare equal to its preimage in EXCEPT.
                let name_bytes: Vec<u8> =
                    row.name.encode_utf16().flat_map(u16::to_le_bytes).collect();
                writeln!(
                    sql,
                    "(N'{}',{},{part},{},{},{attributes},{size},{},{}){}",
                    quote_string(&row.name),
                    digest(&name_bytes),
                    timestamp(&row.creation)?,
                    timestamp(&row.modified)?,
                    row.bytes.len(),
                    digest(&row.bytes),
                    if i + 1 == chunk.len() { ";" } else { "," }
                )
                .unwrap();
            }
        }
        let actual = format!(
            "SELECT FileName COLLATE Latin1_General_100_BIN2, HASHBYTES('SHA2_256',CONVERT(varbinary(256),FileName)), PartNo, CONVERT(varchar(33),Creation,126) COLLATE Latin1_General_100_BIN2, CONVERT(varchar(33),Modified,126) COLLATE Latin1_General_100_BIN2, Attributes, DataSize, CONVERT(bigint,DATALENGTH(BinaryData)), HASHBYTES('SHA2_256',BinaryData) FROM dbo.{table}"
        );
        // Count plus both set differences binds the complete multiset, even
        // if a damaged source table has lost uniqueness of its physical key.
        writeln!(sql, "IF EXISTS ({actual} EXCEPT SELECT * FROM {expected}) OR EXISTS (SELECT * FROM {expected} EXCEPT {actual}) THROW 57304, '{table} snapshot preimage changed', 1;\nDROP TABLE {expected};").unwrap();
    }
    locked_count(&mut sql, "DBSchema", 1);
    locked_count(&mut sql, "SchemaStorage", snapshot.schema_storage.len());
    writeln!(sql, "IF NOT EXISTS (SELECT 1 FROM dbo.DBSchema WHERE HASHBYTES('SHA2_256',SerializedData) = {}) THROW 57304, 'DBSchema snapshot changed', 1;", digest(&snapshot.published_schema)).unwrap();
    for state in &snapshot.schema_storage {
        writeln!(sql, "IF NOT EXISTS (SELECT 1 FROM dbo.SchemaStorage WHERE SchemaID = {} AND Status = {} AND HASHBYTES('SHA2_256',CurrentSchema) = {} AND HASHBYTES('SHA2_256',NewGenCreated) = {} AND HASHBYTES('SHA2_256',NewGenDropped) = {}) THROW 57304, 'SchemaStorage snapshot changed', 1;", state.id, state.status, digest(&state.current_schema), digest(&state.new_generation_created), digest(&state.new_generation_dropped)).unwrap();
    }
    Ok(sql)
}

fn locked_count(sql: &mut String, table: &str, count: usize) {
    writeln!(sql, "SELECT @ibcmd817_snapshot_count = COUNT_BIG(*) FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK) OPTION (EXPAND VIEWS);").unwrap();
    writeln!(sql, "IF @ibcmd817_snapshot_count <> {count} THROW 57304, '{table} snapshot row count changed', 1;").unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::SqlValue;

    fn record(attributes: i64) -> SqlRow {
        SqlRow {
            result_set: 0,
            values: vec![
                SqlValue::Text("row".into()),
                SqlValue::Int(0),
                SqlValue::Text("4026-12-01T01:02:03".into()),
                SqlValue::Text("4026-12-01T04:05:06".into()),
                SqlValue::Int(attributes),
                SqlValue::Int(3),
                SqlValue::Binary(vec![1, 2, 3]),
                SqlValue::Int(3),
            ],
        }
    }

    #[test]
    fn sql_smallint_attribute_bits_and_physical_dates_are_preserved() {
        let row = decode_row(record(-32768)).unwrap();
        assert_eq!(row.attributes, 32768);
        assert_eq!(
            row.creation,
            StoredTimestamp::SqlServer("4026-12-01T01:02:03".into())
        );
        assert_eq!(
            row.modified,
            StoredTimestamp::SqlServer("4026-12-01T04:05:06".into())
        );
        assert_eq!(row.bytes, [1, 2, 3]);
    }

    #[test]
    fn invalid_physical_values_do_not_wrap_or_become_empty() {
        assert!(decode_row(record(32768)).is_err());
        for index in [1, 5] {
            let mut row = record(0);
            row.values[index] = SqlValue::Int(-1);
            assert!(decode_row(row).is_err());
        }
        let mut row = record(0);
        row.values[6] = SqlValue::Null;
        assert!(decode_row(row).is_err());
    }
}
