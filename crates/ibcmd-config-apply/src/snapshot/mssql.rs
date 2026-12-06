//! SQL Server snapshot reader and exact transactional preimage assertion.
//! These do not apply a configuration or synthesize a previous generation.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

use crate::mssql_config_apply::model::{hex_upper, quote_ident, quote_string};
use crate::sql::{Dbms, SqlClient, SqlRow, SqlSession};

use super::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp};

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
    read_using(database, |query, each| client.read_rows(query, &[], each))
}

/// Observe the actual postimage on the caller's still-locked transaction.
pub(crate) fn read_session(
    session: &mut dyn SqlSession,
    database: &str,
) -> Result<ConfigurationSnapshot> {
    read_using(database, |query, each| session.read_rows(query, &[], each))
}

fn read_using(
    database: &str,
    mut read: impl FnMut(&str, &mut dyn FnMut(SqlRow) -> Result<()>) -> Result<()>,
) -> Result<ConfigurationSnapshot> {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectedTable {
    Config,
    ConfigSave,
    Params,
    Files,
}

impl SelectedTable {
    pub(crate) fn sql_name(self) -> &'static str {
        match self {
            Self::Config => "Config",
            Self::ConfigSave => "ConfigSave",
            Self::Params => "Params",
            Self::Files => "Files",
        }
    }
}

/// Complete physical parts of exact selected logical names. Other module or
/// form bodies are not sent over the wire. The matching absence of a selected
/// name is also bound by `guard_named_rows` under the publication lock.
pub(crate) fn read_named_rows(
    client: &dyn SqlClient,
    database: &str,
    table: SelectedTable,
    names: &BTreeSet<String>,
) -> Result<Vec<StoredRow>> {
    let table = table.sql_name();
    let db = quote_ident(database)?;
    let mut out = Vec::new();
    let known: BTreeSet<_> = names.iter().map(|name| name.to_lowercase()).collect();
    ensure!(
        known.len() == names.len(),
        "case-duplicated selected service names"
    );
    let names_vec: Vec<_> = names.iter().collect();
    for batch in names_vec.chunks(1000) {
        let list = batch
            .iter()
            .map(|name| format!("N'{}'", quote_string(name)))
            .collect::<Vec<_>>()
            .join(",");
        client.read_rows(&format!("SELECT FileName, PartNo, CONVERT(varchar(33), Creation, 126), CONVERT(varchar(33), Modified, 126), Attributes, DataSize, BinaryData, DATALENGTH(BinaryData) FROM {db}.dbo.{table} WHERE FileName COLLATE DATABASE_DEFAULT IN ({list}) ORDER BY FileName, PartNo"), &[], &mut |row| {
            let len = usize::try_from(row.i64(7)?)?;
            let row = decode_row(row)?;
            ensure!(row.bytes.len() == len && known.contains(&row.name.to_lowercase()), "selected {table} row differs from exact logical name/length");
            out.push(row);
            Ok(())
        })?;
    }
    super::group_rows(table, &out)?;
    Ok(out)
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
        "IF @@TRANCOUNT = 0 THROW 57304, 'snapshot guard requires a transaction', 1;\nDECLARE @ibcmd817_snapshot_touch int;\n",
    );
    for (table, rows) in [
        ("Config", &snapshot.active),
        ("ConfigSave", &snapshot.staged),
        ("Params", &snapshot.params),
        ("Files", &snapshot.files),
    ] {
        writeln!(sql, "SELECT TOP (1) @ibcmd817_snapshot_touch = NULL FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK);").unwrap();
        let expected = format!("#ibcmd817_snapshot_{table}");
        guard_rows(&mut sql, table, rows, "", &expected)?;
    }
    sql.push_str("SELECT TOP (1) @ibcmd817_snapshot_touch = NULL FROM dbo.DBSchema WITH (TABLOCKX,HOLDLOCK);\nSELECT TOP (1) @ibcmd817_snapshot_touch = NULL FROM dbo.SchemaStorage WITH (TABLOCKX,HOLDLOCK);\n");
    writeln!(sql, "IF (SELECT COUNT_BIG(*) FROM dbo.DBSchema) <> 1 OR NOT EXISTS (SELECT 1 FROM dbo.DBSchema WHERE HASHBYTES('SHA2_256',SerializedData) = {}) THROW 57304, 'DBSchema snapshot changed', 1;", digest(&snapshot.published_schema)).unwrap();
    writeln!(sql, "IF (SELECT COUNT_BIG(*) FROM dbo.SchemaStorage) <> {} THROW 57304, 'SchemaStorage snapshot row count changed', 1;", snapshot.schema_storage.len()).unwrap();
    for state in &snapshot.schema_storage {
        writeln!(sql, "IF NOT EXISTS (SELECT 1 FROM dbo.SchemaStorage WHERE SchemaID = {} AND Status = {} AND HASHBYTES('SHA2_256',CurrentSchema) = {} AND HASHBYTES('SHA2_256',NewGenCreated) = {} AND HASHBYTES('SHA2_256',NewGenDropped) = {}) THROW 57304, 'SchemaStorage snapshot changed', 1;", state.id, state.status, digest(&state.current_schema), digest(&state.new_generation_created), digest(&state.new_generation_dropped)).unwrap();
    }
    Ok(sql)
}

/// The existing exclusive executor acquires all four table locks first.
/// Guard the exact selected set, including names that did not physically
/// exist in ConfigSave, not merely the hashes of parts that did exist.
///
/// SQL Server compiles the complete publication batch before executing a
/// DROP, so every composing planner owns a separate temporary namespace.
/// Full-snapshot guards retain their own, unsuffixed namespace.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SelectedGuardScope {
    HelpInputs,
    StructuralEpoch,
    Template,
    Mobile,
}

impl SelectedGuardScope {
    fn suffix(self) -> &'static str {
        match self {
            Self::HelpInputs => "help",
            Self::StructuralEpoch => "structural_epoch",
            Self::Template => "template",
            Self::Mobile => "mobile",
        }
    }
}

pub(crate) fn guard_named_rows(
    scope: SelectedGuardScope,
    table: SelectedTable,
    names: &BTreeSet<String>,
    rows: &[StoredRow],
) -> Result<String> {
    let table = table.sql_name();
    super::group_rows(table, rows)?;
    let known: BTreeSet<_> = names.iter().map(|name| name.to_lowercase()).collect();
    ensure!(
        known.len() == names.len() && rows.iter().all(|r| known.contains(&r.name.to_lowercase())),
        "unselected or case-duplicated service row"
    );
    if names.is_empty() {
        return Ok(String::new());
    }
    let scope = scope.suffix();
    let selected = format!("#ibcmd817_help_names_{table}_{scope}");
    let expected = format!("#ibcmd817_snapshot_{table}_{scope}");
    let mut sql = format!(
        "IF @@TRANCOUNT = 0 THROW 57304, 'selected snapshot guard requires a transaction', 1;\nCREATE TABLE {selected}(FileName nvarchar(128) COLLATE DATABASE_DEFAULT NOT NULL PRIMARY KEY);\n"
    );
    let names: Vec<_> = names.iter().collect();
    for chunk in names.chunks(1000) {
        writeln!(sql, "INSERT INTO {selected} VALUES").unwrap();
        for (index, name) in chunk.iter().enumerate() {
            ensure!(
                !name.is_empty() && name.encode_utf16().count() <= 128 && !name.contains('\0'),
                "invalid SQL selected service name"
            );
            writeln!(
                sql,
                "(N'{}'){}",
                quote_string(name),
                if index + 1 == chunk.len() { ";" } else { "," }
            )
            .unwrap();
        }
    }
    let filter =
        format!(" WHERE FileName COLLATE DATABASE_DEFAULT IN (SELECT FileName FROM {selected})");
    guard_rows(&mut sql, table, rows, &filter, &expected)?;
    writeln!(sql, "DROP TABLE {selected};").unwrap();
    Ok(sql)
}

fn guard_rows(
    sql: &mut String,
    table: &str,
    rows: &[StoredRow],
    filter: &str,
    expected: &str,
) -> Result<()> {
    writeln!(sql, "IF (SELECT COUNT_BIG(*) FROM dbo.{table}{filter}) <> {} THROW 57304, '{table} snapshot row count changed', 1;", rows.len()).unwrap();
    if rows.is_empty() {
        return Ok(());
    }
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
            let name_bytes: Vec<u8> = row.name.encode_utf16().flat_map(u16::to_le_bytes).collect();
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
        "SELECT FileName COLLATE Latin1_General_100_BIN2, HASHBYTES('SHA2_256',CONVERT(varbinary(256),FileName)), PartNo, CONVERT(varchar(33),Creation,126) COLLATE Latin1_General_100_BIN2, CONVERT(varchar(33),Modified,126) COLLATE Latin1_General_100_BIN2, Attributes, DataSize, CONVERT(bigint,DATALENGTH(BinaryData)), HASHBYTES('SHA2_256',BinaryData) FROM dbo.{table}{filter}"
    );
    // The expected keys are unique. Count and both set differences detect
    // duplicate physical rows in place of a missing expected row.
    writeln!(sql, "IF EXISTS ({actual} EXCEPT SELECT * FROM {expected}) OR EXISTS (SELECT * FROM {expected} EXCEPT {actual}) THROW 57304, '{table} snapshot preimage changed', 1;\nDROP TABLE {expected};").unwrap();
    Ok(())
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

    #[test]
    fn named_service_guard_accounts_for_present_and_absent_names_and_every_part() {
        let mut first = decode_row(record(0)).unwrap();
        first.name = "userDocs_ru.bin".into();
        first.data_size = 6;
        let mut second = first.clone();
        second.part = 1;
        let names = BTreeSet::from([first.name.clone(), "userDocs_en.bin".into()]);
        let guard = guard_named_rows(
            SelectedGuardScope::HelpInputs,
            SelectedTable::Files,
            &names,
            &[first.clone(), second.clone()],
        )
        .unwrap();
        assert!(guard.contains("N'userDocs_en.bin'") && guard.contains("N'userDocs_ru.bin'"));
        assert!(guard.contains("#ibcmd817_help_names_Files") && guard.contains("<> 2 THROW"));
        assert!(
            guard.contains("HASHBYTES('SHA2_256',BinaryData)") && guard.contains("EXCEPT SELECT")
        );
        assert!(
            guard.contains("SELECT * FROM #ibcmd817_snapshot_Files_help EXCEPT SELECT FileName")
                && guard.contains("FROM dbo.Files WHERE FileName COLLATE DATABASE_DEFAULT IN (SELECT FileName FROM #ibcmd817_help_names_Files_help))"),
            "selected guard must compare expected-minus-actual with the same filter"
        );
        second.part = 2;
        assert!(
            guard_named_rows(
                SelectedGuardScope::HelpInputs,
                SelectedTable::Files,
                &names,
                &[first.clone(), second]
            )
            .is_err()
        );
        assert!(
            guard_named_rows(
                SelectedGuardScope::HelpInputs,
                SelectedTable::Files,
                &names,
                &[first]
            )
            .is_err()
        );
    }

    #[test]
    fn composed_full_and_selected_guards_have_unique_temp_tables() {
        let row = decode_row(record(0)).unwrap();
        let source = ConfigurationSnapshot {
            active: vec![row.clone()],
            staged: vec![row.clone()],
            params: vec![row.clone()],
            files: vec![row.clone()],
            published_schema: vec![1],
            schema_storage: vec![],
        };
        let names = BTreeSet::from([row.name.clone()]);
        let mut composed = guard_sql(&source).unwrap();
        for scope in [
            SelectedGuardScope::HelpInputs,
            SelectedGuardScope::StructuralEpoch,
            SelectedGuardScope::Template,
            SelectedGuardScope::Mobile,
        ] {
            for table in [
                SelectedTable::Config,
                SelectedTable::ConfigSave,
                SelectedTable::Params,
                SelectedTable::Files,
            ] {
                composed.push_str(
                    &guard_named_rows(scope, table, &names, std::slice::from_ref(&row)).unwrap(),
                );
            }
        }
        // SQL Server compiles a single publication batch and refuses a
        // second CREATE TABLE of the same local name even after its DROP.
        let creates = composed
            .lines()
            .filter_map(|line| line.strip_prefix("CREATE TABLE "))
            .map(|line| {
                line.split(|ch: char| ch.is_whitespace() || ch == '(')
                    .next()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(creates.len(), 4 + 4 * 4 * 2);
        assert_eq!(
            creates.len(),
            creates.iter().copied().collect::<BTreeSet<_>>().len()
        );
    }
}
