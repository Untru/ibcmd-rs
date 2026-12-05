//! Admission and physical compare-and-swap for direct XML import.
//!
//! Snapshot hashes include every physical header field and the entire payload.
//! The same expression is used at capture and under publication table locks.

use std::fmt::Write;

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

#[cfg(all(test, feature = "mssql-live-tests"))]
mod live;

const MIN_MAJOR: u32 = 15;
const MIN_COMPATIBILITY: u32 = 110;
const DYNAMIC_PARAMS: &str =
    "WHERE FileName = N'DynamicallyUpdated' OR CHARINDEX(N'_dynupdate_', FileName) > 0";

fn ident(value: &str) -> String {
    format!("[{}]", value.replace(']', "]]"))
}
fn literal(value: &str) -> String {
    value.replace('\'', "''")
}

/// Stage prepared physical rows from a uniquely named tempdb table into
/// ConfigSave. The caller wraps this body with its import snapshot/live guard.
/// Native creation gives both storage FileName columns the infobase's own
/// collation (docs/apply/native-infobase-create.md, sections 3–4). The tempdb
/// table may have another collation; only its name expressions must take the
/// target collation, not a guessed locale or the database's own columns.
pub fn build_bulk_stage_apply_body(
    database: &str,
    table: &str,
    staged_rows: usize,
    expected_total_rows: usize,
    require_empty_config_save: bool,
) -> String {
    build_bulk_stage_apply_body_with_version(
        database,
        table,
        staged_rows,
        expected_total_rows,
        require_empty_config_save,
        BulkVersionRow::CopyActive,
    )
}

/// Whether the source planner has derived a new independently stored
/// `version` service row. The logical `versions` index is always staged
/// separately; the root pointer is never supplied by the bulk rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BulkVersionRow {
    CopyActive,
    Projected,
}

impl BulkVersionRow {
    pub const fn copied_stable_rows(self) -> usize {
        match self {
            Self::CopyActive => 2,
            Self::Projected => 1,
        }
    }
}

pub fn build_bulk_stage_apply_body_with_version(
    database: &str,
    table: &str,
    staged_rows: usize,
    expected_total_rows: usize,
    require_empty_config_save: bool,
    version: BulkVersionRow,
) -> String {
    let stage = format!("tempdb.dbo.{}", ident(table));
    let empty_stage_guard = if require_empty_config_save {
        "IF EXISTS (SELECT 1 FROM dbo.ConfigSave WITH (UPDLOCK, HOLDLOCK))\n    THROW 55006, 'import files cannot replace an existing ConfigSave stage', 1;\n"
    } else {
        ""
    };
    let stable_filter = match version {
        BulkVersionRow::CopyActive => "FileName IN (N'root', N'version')",
        BulkVersionRow::Projected => "FileName = N'root'",
    };
    let projected_count = usize::from(version == BulkVersionRow::Projected);
    let stable_count = version.copied_stable_rows();
    format!(
        "SET NOCOUNT ON;\n\
         SET XACT_ABORT ON;\n\
         USE {db};\n\
         IF (SELECT COUNT_BIG(*) FROM sys.columns WHERE object_id IN (OBJECT_ID(N'dbo.Config', N'U'), OBJECT_ID(N'dbo.ConfigSave', N'U')) AND name = N'FileName' AND collation_name = CONVERT(sysname, DATABASEPROPERTYEX(DB_NAME(), 'Collation'))) <> 2\n\
             THROW 55007, 'Config and ConfigSave FileName must have the native infobase collation', 1;\n\
         IF (SELECT COUNT_BIG(*) FROM {stage}) <> {staged_rows}\n\
             THROW 55002, 'bcp loaded an unexpected number of staged rows', 1;\n\
         IF EXISTS (SELECT 1 FROM {stage} GROUP BY FileName COLLATE DATABASE_DEFAULT, DataSize HAVING SUM(DATALENGTH(BinaryData)) <> DataSize)\n\
             THROW 55003, 'A staged row lost bytes on its way in', 1;\n\
         IF EXISTS (SELECT 1 FROM {stage} WHERE FileName COLLATE DATABASE_DEFAULT = N'root')\n\
            OR (SELECT COUNT_BIG(*) FROM {stage} WHERE FileName COLLATE DATABASE_DEFAULT = N'version') <> {projected_count}\n\
            OR EXISTS (SELECT 1 FROM {stage} WHERE FileName COLLATE DATABASE_DEFAULT = N'version' AND (Kind <> 1 OR PartNo <> 0))\n\
             THROW 55008, 'Unexpected prepared root or version service row', 1;\n\
         IF EXISTS (SELECT 1 FROM {stage} s WHERE s.Kind = 1 AND NOT EXISTS\n\
                    (SELECT 1 FROM dbo.Config c WHERE c.FileName = s.FileName COLLATE DATABASE_DEFAULT AND c.PartNo = 0))\n\
             THROW 55001, 'A staged metadata row has no Config row to take its attributes from', 1;\n\
         BEGIN TRAN;\n\
         {empty_stage_guard}DELETE FROM dbo.ConfigSave;\n\
         INSERT INTO dbo.ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT FileName, DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), Attributes, DataSize, BinaryData, PartNo\n\
         FROM dbo.Config\n\
         WHERE {stable_filter} AND PartNo = 0;\n\
         IF @@ROWCOUNT <> {stable_count} THROW 55000, 'Unexpected number of stable Config rows copied into ConfigSave', 1;\n\
         INSERT INTO dbo.ConfigSave (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo)\n\
         SELECT s.FileName, DATEADD(year, 2000, SYSUTCDATETIME()), DATEADD(year, 2000, SYSUTCDATETIME()), ISNULL(c.Attributes, 0), s.DataSize, s.BinaryData, s.PartNo\n\
         FROM {stage} s\n\
         LEFT JOIN dbo.Config c ON c.FileName = s.FileName COLLATE DATABASE_DEFAULT AND c.PartNo = 0;\n\
         IF (SELECT COUNT_BIG(*) FROM dbo.ConfigSave) <> {expected_total_rows}\n\
             THROW 56999, 'Unexpected ConfigSave row count after source tree staging', 1;\n\
         COMMIT;\n\
         DROP TABLE {stage};\n",
        db = ident(database),
    )
}

/// A plain-text result; old servers can evaluate it without JSON or aggregates.
pub fn engine_query(database: &str) -> String {
    format!(
        "SET NOCOUNT ON; SELECT N'IBCMD_ENGINE' AS protocol, \
         CONVERT(nvarchar(128), SERVERPROPERTY(N'ProductVersion')) AS product_version, compatibility_level \
         FROM sys.databases WHERE name = N'{}';",
        literal(database)
    )
}

/// Reject unsupported or incomplete facts before issuing engine-specific SQL.
pub fn require_engine(reply: &str) -> Result<String> {
    let fields = reply.split('|').collect::<Vec<_>>();
    ensure!(
        fields.len() == 3 && fields[0] == "IBCMD_ENGINE",
        "SQL Server version facts are unavailable; direct import requires SQL Server 2019 (15.x)+"
    );
    let version = fields[1];
    let components = version.split('.').collect::<Vec<_>>();
    let parsed = components
        .iter()
        .map(|part| part.parse::<u32>())
        .collect::<std::result::Result<Vec<_>, _>>();
    let supported = parsed.is_ok_and(|parts| parts.len() == 4 && parts[0] >= MIN_MAJOR);
    ensure!(
        supported,
        "direct import requires SQL Server 2019 (15.x)+; reported version: {version:?}"
    );
    let compatibility = fields[2]
        .parse::<u32>()
        .context("SQL Server database compatibility level is unavailable")?;
    ensure!(
        compatibility >= MIN_COMPATIBILITY,
        "direct import requires database compatibility level 110 or newer; reported: {compatibility}"
    );
    Ok(version.to_owned())
}

#[derive(Clone, Debug)]
struct Fingerprint {
    rows: i64,
    sha256: String,
}

fn fingerprint_assignments(table: &str, variable: &str, exclusive: bool) -> String {
    let locks = if exclusive {
        "TABLOCKX, HOLDLOCK"
    } else {
        "TABLOCK, HOLDLOCK"
    };
    let predicate = if table == "Params" {
        DYNAMIC_PARAMS
    } else {
        ""
    };
    format!(
        "SELECT @{variable}Rows = COUNT_BIG(*), @{variable}Hash = \
         CASE WHEN COUNT_BIG(RowHash) <> COUNT_BIG(*) THEN NULL ELSE \
         HASHBYTES('SHA2_256', COALESCE(STRING_AGG(CONVERT(varchar(max), RowHash, 2), '') \
         WITHIN GROUP (ORDER BY RowHash), CONVERT(varchar(max), ''))) END \
         FROM (SELECT HASHBYTES('SHA2_256', \
         CONVERT(varbinary(max), N'ibcmd-rs:import-row-v1') + \
         CONVERT(binary(8), DATALENGTH(CONVERT(varbinary(max), FileName))) + CONVERT(varbinary(max), FileName) + \
         CONVERT(binary(4), PartNo) + CONVERT(binary(8), Attributes) + CONVERT(binary(8), DataSize) + \
         CONVERT(binary(8), DATALENGTH(BinaryData)) + HASHBYTES('SHA2_256', CONVERT(varbinary(max), BinaryData)) + \
         CONVERT(binary(33), CONVERT(varchar(33), Creation, 126)) + \
         CONVERT(binary(33), CONVERT(varchar(33), Modified, 126))) AS RowHash \
         FROM dbo.{table} WITH ({locks}) {predicate}) AS ImportPhysicalRows;\n"
    )
}

fn declarations() -> &'static str {
    "DECLARE @ImportConfigRows bigint, @ImportConfigHash varbinary(32), \
     @ImportSaveRows bigint, @ImportSaveHash varbinary(32), \
     @ImportParamsRows bigint, @ImportParamsHash varbinary(32);\n"
}
fn assignments(exclusive: bool) -> String {
    [
        fingerprint_assignments("Config", "ImportConfig", exclusive),
        fingerprint_assignments("ConfigSave", "ImportSave", exclusive),
        fingerprint_assignments("Params", "ImportParams", exclusive),
    ]
    .concat()
}

/// Capture headers, payloads, absent rows, the staged preimage and database identity
/// under one short read transaction. The row is decoded and serialized by the client.
pub fn snapshot_query(database: &str, configuration_uuid: Option<&str>) -> String {
    let configuration = configuration_uuid.map_or_else(
        || "0".to_owned(),
        |uuid| {
            format!(
                "(SELECT COUNT_BIG(*) FROM dbo.Config WHERE FileName = N'{}' AND PartNo = 0)",
                literal(uuid)
            )
        },
    );
    format!(
        "SET NOCOUNT ON; SET XACT_ABORT ON; USE {db}; BEGIN TRY BEGIN TRAN;\n\
         {declarations}{assignments}\
         DECLARE @ImportDatabaseGuid uniqueidentifier = \
         (SELECT database_guid FROM master.sys.database_recovery_status WHERE database_id = DB_ID());\n\
         IF @ImportDatabaseGuid IS NULL OR @ImportConfigHash IS NULL OR @ImportSaveHash IS NULL OR @ImportParamsHash IS NULL \
         THROW 55190, 'import preparation identity or physical row data is unavailable', 1;\n\
         SELECT N'IBCMD_IMPORT' AS protocol, CONVERT(varchar(36), @ImportDatabaseGuid) AS database_guid, \
         @ImportConfigRows AS config_rows, CONVERT(varchar(64), @ImportConfigHash, 2) AS config_hash, \
         @ImportSaveRows AS save_rows, CONVERT(varchar(64), @ImportSaveHash, 2) AS save_hash, \
         @ImportParamsRows AS params_rows, CONVERT(varchar(64), @ImportParamsHash, 2) AS params_hash, {configuration} AS configuration_rows;\n\
         COMMIT; END TRY BEGIN CATCH IF @@TRANCOUNT > 0 ROLLBACK; THROW; END CATCH;",
        db = ident(database),
        declarations = declarations(),
        assignments = assignments(false)
    )
}

/// The exact target used for mode selection and compilation.
#[derive(Clone, Debug)]
pub struct ImportSnapshot {
    database_guid: String,
    config: Fingerprint,
    save: Fingerprint,
    params: Fingerprint,
    configuration_rows: i64,
}

impl ImportSnapshot {
    pub fn parse(reply: &str) -> Result<Self> {
        let fields = reply.split('|').collect::<Vec<_>>();
        ensure!(
            fields.len() == 9 && fields[0] == "IBCMD_IMPORT",
            "invalid import preparation reply"
        );
        let guid = fields[1];
        ensure!(
            guid.len() == 36
                && guid.bytes().enumerate().all(|(i, b)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                })
                && guid.bytes().any(|b| b.is_ascii_hexdigit() && b != b'0'),
            "invalid import database GUID"
        );
        let fingerprint = |row: &str, hash: &str| -> Result<Fingerprint> {
            let rows = row.parse::<i64>().context("invalid import row count")?;
            ensure!(
                rows >= 0 && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid import physical fingerprint"
            );
            Ok(Fingerprint {
                rows,
                sha256: hash.to_owned(),
            })
        };
        let config = fingerprint(fields[2], fields[3])?;
        let save = fingerprint(fields[4], fields[5])?;
        let params = fingerprint(fields[6], fields[7])?;
        let configuration_rows = fields[8]
            .parse::<i64>()
            .context("invalid configuration row count")?;
        ensure!(
            (0..=1).contains(&configuration_rows) && configuration_rows <= config.rows,
            "invalid configuration inventory"
        );
        Ok(Self {
            database_guid: guid.to_owned(),
            config,
            save,
            params,
            configuration_rows,
        })
    }

    pub fn config_rows(&self) -> i64 {
        self.config.rows
    }
    pub fn holds_configuration(&self) -> bool {
        self.configuration_rows != 0
    }

    fn locked_checks(&self) -> String {
        let mut sql = declarations().to_owned();
        sql.push_str(&assignments(true));
        writeln!(sql,
            "IF (SELECT database_guid FROM master.sys.database_recovery_status WHERE database_id = DB_ID()) IS NULL \
             OR (SELECT database_guid FROM master.sys.database_recovery_status WHERE database_id = DB_ID()) <> CONVERT(uniqueidentifier, N'{}') \
             THROW 55191, 'database identity changed after import preparation', 1;", self.database_guid).unwrap();
        for (variable, expected) in [
            ("ImportConfig", &self.config),
            ("ImportSave", &self.save),
            ("ImportParams", &self.params),
        ] {
            writeln!(sql, "IF @{variable}Hash IS NULL OR @{variable}Rows <> {} OR @{variable}Hash <> 0x{} \
                THROW 55191, 'target changed after import preparation; ConfigSave was not replaced', 1;",
                expected.rows, expected.sha256).unwrap();
        }
        sql
    }

    /// Keep a generated publication inside one outer transaction. Its own
    /// nested COMMIT cannot release locks or publish before the final checks.
    /// The caller acquires the LIVE application lock outside this wrapper.
    pub fn protect(
        &self,
        database: &str,
        table: &str,
        parts: &[PreparedPart<'_>],
        body: &str,
    ) -> Result<String> {
        let checks = self.locked_checks();
        let staged = prepared_parts_sql(table, parts)?;
        let published = published_parts_sql(parts.len());
        Ok(format!(
            "SET XACT_ABORT ON; USE {database}; BEGIN TRY BEGIN TRAN;\n{checks}{staged}\n{body}\n{published}\nCOMMIT;\n\
             END TRY BEGIN CATCH IF @@TRANCOUNT > 0 ROLLBACK; THROW; END CATCH;",
            database = ident(database),
        ))
    }
}

/// One part after platform chunking, before transport.
pub struct PreparedPart<'a> {
    pub file_name: &'a str,
    pub requires_config_row: bool,
    pub data_size: usize,
    pub part_no: i32,
    pub bytes: &'a [u8],
}

fn prepared_parts_sql(table: &str, parts: &[PreparedPart<'_>]) -> Result<String> {
    let mut sql = String::from(
        "DECLARE @ImportExpectedParts TABLE (FileName nvarchar(128) COLLATE Latin1_General_100_BIN2 NOT NULL, \
         Kind tinyint NOT NULL, DataSize bigint NOT NULL, PartNo int NOT NULL, ByteLength bigint NOT NULL, \
         PayloadHash binary(32) NOT NULL, PRIMARY KEY(FileName, PartNo));\n",
    );
    for batch in parts.chunks(1000) {
        sql.push_str("INSERT INTO @ImportExpectedParts VALUES\n");
        for (index, part) in batch.iter().enumerate() {
            ensure!(
                !part.file_name.is_empty()
                    && part.file_name.encode_utf16().count() <= 128
                    && part.part_no >= 0,
                "invalid prepared part identity"
            );
            let size =
                i64::try_from(part.data_size).context("prepared data size exceeds SQL bigint")?;
            let length =
                i64::try_from(part.bytes.len()).context("prepared part exceeds SQL bigint")?;
            let hash = Sha256::digest(part.bytes);
            writeln!(
                sql,
                "{}(N'{}', {}, {size}, {}, {length}, 0x{hash:x})",
                if index == 0 { "" } else { "," },
                literal(part.file_name),
                u8::from(part.requires_config_row),
                part.part_no
            )
            .unwrap();
        }
        sql.push_str(";\n");
    }
    let actual = format!(
        "SELECT CONVERT(varbinary(max), FileName), CONVERT(bigint, DATALENGTH(FileName)), Kind, DataSize, PartNo, \
         CONVERT(bigint, DATALENGTH(BinaryData)), HASHBYTES('SHA2_256', CONVERT(varbinary(max), BinaryData)) \
         FROM tempdb.dbo.{}",
        ident(table)
    );
    let expected = "SELECT CONVERT(varbinary(max), FileName), CONVERT(bigint, DATALENGTH(FileName)), \
        Kind, DataSize, PartNo, ByteLength, PayloadHash FROM @ImportExpectedParts";
    // EXCEPT alone discards duplicates, so independently check exact physical count.
    writeln!(
        sql,
        "IF (SELECT COUNT_BIG(*) FROM tempdb.dbo.{table}) <> {count} \
         OR EXISTS ({expected} EXCEPT {actual}) \
         OR EXISTS ({actual} EXCEPT {expected}) \
         THROW 55192, 'loaded staging parts differ from the complete prepared bytes', 1;",
        table = ident(table),
        count = parts.len()
    )
    .unwrap();
    Ok(sql)
}

fn published_parts_sql(count: usize) -> String {
    let actual = "SELECT CONVERT(varbinary(max), FileName), CONVERT(bigint, DATALENGTH(FileName)), DataSize, PartNo, \
        CONVERT(bigint, DATALENGTH(BinaryData)), HASHBYTES('SHA2_256', CONVERT(varbinary(max), BinaryData)) \
        FROM dbo.ConfigSave WHERE FileName COLLATE Latin1_General_100_BIN2 IN \
        (SELECT FileName FROM @ImportExpectedParts)";
    let expected = "SELECT CONVERT(varbinary(max), FileName), CONVERT(bigint, DATALENGTH(FileName)), \
        DataSize, PartNo, ByteLength, PayloadHash FROM @ImportExpectedParts";
    format!(
        "IF (SELECT COUNT_BIG(*) FROM dbo.ConfigSave WHERE FileName COLLATE Latin1_General_100_BIN2 IN \
         (SELECT FileName FROM @ImportExpectedParts)) <> {count} \
         OR EXISTS ({expected} EXCEPT {actual}) OR EXISTS ({actual} EXCEPT {expected}) \
         THROW 55193, 'published ConfigSave parts differ from the complete prepared bytes', 1;\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_stage_projected_version_must_not_copy_the_active_version() {
        // The ordinary first/last PaletteColor stage needs one prepared
        // version row in addition to its other parts. Only root remains a
        // stable row copied from the active configuration.
        let sql = build_bulk_stage_apply_body_with_version(
            "Native db",
            "prepared_rows",
            6,
            7,
            true,
            BulkVersionRow::Projected,
        );
        assert!(
            sql.contains("WHERE FileName = N'root' AND PartNo = 0;"),
            "a prepared version row must replace the active version, not copy it"
        );
        assert!(sql.contains("IF @@ROWCOUNT <> 1 THROW 55000"));
        assert!(sql.contains("FROM dbo.ConfigSave) <> 7"));
        assert!(sql.contains("FileName COLLATE DATABASE_DEFAULT = N'version') <> 1"));
        assert!(sql.contains("Kind <> 1 OR PartNo <> 0"));
        let ordinary = build_bulk_stage_apply_body("Native db", "prepared_rows", 5, 7, true);
        assert!(ordinary.contains("WHERE FileName IN (N'root', N'version') AND PartNo = 0;"));
        assert!(ordinary.contains("FileName COLLATE DATABASE_DEFAULT = N'version') <> 0"));
    }

    #[test]
    fn incremental_bulk_stage_uses_verified_infobase_filename_collation() {
        let sql = build_bulk_stage_apply_body("Native db", "prepared]rows", 5, 7, true);
        // The native target FileName columns inherit the infobase collation,
        // which can differ from tempdb. Neither the stable target columns nor
        // the byte-level prepared-part proof may be coerced to another locale.
        let use_database = sql.find("USE [Native db];").unwrap();
        let guard = sql
            .find("collation_name = CONVERT(sysname, DATABASEPROPERTYEX(DB_NAME(), 'Collation'))")
            .expect("verify both native storage columns use the target DB collation");
        let delete = sql.find("DELETE FROM dbo.ConfigSave").unwrap();
        assert!(use_database < guard && guard < delete);
        assert_eq!(
            sql.matches("c.FileName = s.FileName COLLATE DATABASE_DEFAULT AND c.PartNo = 0")
                .count(),
            2
        );
        assert!(sql.contains("GROUP BY FileName COLLATE DATABASE_DEFAULT, DataSize"));
        assert!(!sql.contains("c.FileName COLLATE"));
        assert!(sql.contains("tempdb.dbo.[prepared]]rows]"));
        assert!(sql.contains("FROM dbo.ConfigSave WITH (UPDLOCK, HOLDLOCK)"));
        assert!(sql.contains("ISNULL(c.Attributes, 0)"));
    }

    fn snapshot() -> ImportSnapshot {
        let hash = "A".repeat(64);
        ImportSnapshot::parse(&format!(
            "IBCMD_IMPORT|11111111-1111-4111-8111-111111111111|1|{hash}|0|{hash}|0|{hash}|1"
        ))
        .unwrap()
    }

    #[test]
    fn engine_admission_is_explicit_and_fail_closed() {
        for version in ["15.0.2000.5", "16.0.1000.1", "17.0.1135.8"] {
            assert_eq!(
                require_engine(&format!("IBCMD_ENGINE|{version}|150")).unwrap(),
                version
            );
        }
        for reply in [
            "IBCMD_ENGINE|11.0.7001.0|110",
            "IBCMD_ENGINE|14.0.1000.1|140",
            "IBCMD_ENGINE|15.0.2000.5|100",
            "IBCMD_ENGINE||150",
            "IBCMD_ENGINE|15.x|150",
            "",
        ] {
            assert!(require_engine(reply).is_err(), "{reply}");
        }
        assert!(!engine_query("db").contains("FOR JSON"));
    }

    #[test]
    fn snapshot_rejects_unknown_missing_and_ambiguous_facts() {
        let hash = "A".repeat(64);
        for reply in [
            format!(
                "IBCMD_IMPORT|00000000-0000-0000-0000-000000000000|1|{hash}|0|{hash}|0|{hash}|1"
            ),
            format!(
                "IBCMD_IMPORT|11111111-1111-4111-8111-111111111111|-1|{hash}|0|{hash}|0|{hash}|0"
            ),
            format!(
                "IBCMD_IMPORT|11111111-1111-4111-8111-111111111111|2|{hash}|0|{hash}|0|{hash}|2"
            ),
            "IBCMD_IMPORT|missing".to_owned(),
        ] {
            assert!(ImportSnapshot::parse(&reply).is_err());
        }
    }

    #[test]
    fn locked_capture_covers_headers_full_payloads_and_absence_without_json() {
        let sql = snapshot_query("db]name", Some("owner'uuid"));
        assert!(sql.contains("USE [db]]name]"));
        assert!(sql.contains("N'owner''uuid'"));
        for field in [
            "Creation",
            "Modified",
            "Attributes",
            "DataSize",
            "PartNo",
            "FileName",
            "BinaryData",
        ] {
            assert!(sql.contains(field));
        }
        assert!(sql.contains("CONVERT(varbinary(max), BinaryData)"));
        assert!(sql.contains("STRING_AGG(CONVERT(varchar(max), RowHash, 2)"));
        assert!(!sql.contains("FOR JSON"));
        assert!(!sql.contains("SUBSTRING"));
    }

    #[test]
    fn publication_guards_complete_long_parts_inside_transaction() {
        let mut bytes = vec![0xA7; 10001];
        let render = |bytes: &[u8]| {
            snapshot()
                .protect(
                    "db",
                    "stage]name",
                    &[PreparedPart {
                        file_name: "file'name",
                        requires_config_row: true,
                        data_size: bytes.len(),
                        part_no: 0,
                        bytes,
                    }],
                    "USE [db]; BEGIN TRAN; DELETE FROM dbo.ConfigSave; COMMIT;",
                )
                .unwrap()
        };
        let original = render(&bytes);
        bytes[10000] ^= 1;
        assert_ne!(
            render(&bytes),
            original,
            "the tail beyond8000 bytes must affect the guard"
        );
        let transaction = original.find("BEGIN TRAN;").unwrap();
        let lock = original.find("TABLOCKX, HOLDLOCK").unwrap();
        let expected = original.find("@ImportExpectedParts").unwrap();
        let write = original.find("DELETE FROM dbo.ConfigSave").unwrap();
        assert!(transaction < lock && lock < expected && expected < write);
        assert!(original.contains("COUNT_BIG(*) FROM tempdb.dbo.[stage]]name]) <> 1"));
        assert!(original.contains("N'file''name'"));
        assert!(original.contains("IF @@TRANCOUNT > 0 ROLLBACK"));
    }

    #[test]
    fn transaction_words_in_a_quoted_database_name_remain_data() {
        let body = "USE [BEGIN TRAN; COMMIT;]; BEGIN TRAN; DELETE FROM dbo.ConfigSave; COMMIT;";
        let result = snapshot()
            .protect("BEGIN TRAN; COMMIT;", "stage", &[], body)
            .unwrap();
        assert!(
            result.contains("USE [BEGIN TRAN; COMMIT;];"),
            "quoted database name was rewritten as transaction syntax"
        );
    }
}
