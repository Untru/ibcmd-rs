//! Opt-in SQL Server 2019 controls. Every write belongs to a newly created database.

use super::*;
use crate::sql::{ScriptVariables, SqlExec, SqlLogin, SqlParam, SqlTarget};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch {
    sql: SqlExec,
    database: String,
    stage: String,
    directory: PathBuf,
    created: bool,
}

impl Scratch {
    fn new() -> Result<Self> {
        Self::new_with_collation(None)
    }

    fn new_with_collation(collation: Option<NativeTestCollation>) -> Result<Self> {
        let server = std::env::var("IBCMD_RS_TEST_SQL_SERVER")
            .context("explicit test SQL endpoint required")?;
        let login = if std::env::var("IBCMD_RS_TEST_SQL_INTEGRATED").as_deref() == Ok("1") {
            SqlLogin::Integrated
        } else {
            let user = std::env::var("IBCMD_RS_TEST_SQL_USER")
                .context("explicit existing test login required")?;
            let password = std::env::var("IBCMD_RS_TEST_SQL_PASSWORD")
                .context("test password environment binding required")?;
            SqlLogin::Sql {
                user,
                password: Some(password),
            }
        };
        let root = PathBuf::from(
            std::env::var("IBCMD_RS_IMPORT_TEST_ROOT")
                .context("explicit F-drive test root required")?,
        );
        ensure!(
            root.is_absolute()
                && root
                    .to_string_lossy()
                    .to_ascii_uppercase()
                    .starts_with("F:"),
            "the test root must be an absolute F path"
        );
        let suffix = format!(
            "{}_{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        );
        let database = format!("ibcmd_rs_572_guard_{suffix}");
        let stage = format!("ibcmd_rs_572_stage_{suffix}");
        let directory = root.join(&database);
        std::fs::create_dir(&directory)?;
        let sql = SqlExec::sql_server(SqlTarget {
            server,
            database: None,
            login,
            trust_server_certificate: true,
        })?;
        let mut scratch = Self {
            sql,
            database,
            stage,
            directory,
            created: false,
        };
        let data = literal(&scratch.directory.join("database.mdf").to_string_lossy());
        let log = literal(&scratch.directory.join("database.ldf").to_string_lossy());
        scratch.execute(&format!(
            "USE master; IF DB_ID(N'{name}') IS NOT NULL THROW 55199, 'test database already exists', 1; \
             CREATE DATABASE {database} ON PRIMARY (NAME=N'{name}_data', FILENAME=N'{data}', SIZE=16MB) \
             LOG ON (NAME=N'{name}_log', FILENAME=N'{log}', SIZE=16MB){collation};",
            name=literal(&scratch.database), database=ident(&scratch.database),
            collation=collation.map(|c|format!(" COLLATE {}",c.name())).unwrap_or_default()
        ), &[])?;
        scratch.created = true;
        for table in ["Config", "ConfigSave", "Params"] {
            scratch.execute(&format!(
                "USE {}; CREATE TABLE dbo.{table} (FileName nvarchar(128) NOT NULL, Creation datetime2(7) NOT NULL, \
                 Modified datetime2(7) NOT NULL, Attributes int NOT NULL, DataSize bigint NOT NULL, \
                 BinaryData varbinary(max) NOT NULL, PartNo int NOT NULL);", ident(&scratch.database)
            ), &[])?;
        }
        scratch.execute(&format!(
            "CREATE TABLE tempdb.dbo.{} (FileName nvarchar(128) NOT NULL, Kind tinyint NOT NULL, DataSize bigint NOT NULL, \
             PartNo int NOT NULL, BinaryData varbinary(max) NOT NULL);", ident(&scratch.stage)
        ), &[])?;
        Ok(scratch)
    }

    fn execute(&self, sql: &str, params: &[SqlParam<'_>]) -> Result<()> {
        self.sql.client().unwrap().execute(sql, params).map(drop)
    }

    fn record(&self) -> Result<String> {
        let rows = self
            .sql
            .client()
            .unwrap()
            .query_rows(&snapshot_query(&self.database, None), &[])?;
        ensure!(rows.len() == 1, "snapshot must return exactly one row");
        Ok(rows[0]
            .values
            .iter()
            .map(crate::sql::SqlValue::to_text)
            .collect::<Vec<_>>()
            .join("|"))
    }

    fn reset(&self, parts: &[PreparedPart<'_>]) -> Result<()> {
        self.execute(&format!(
            "USE {}; DELETE FROM dbo.Config; DELETE FROM dbo.ConfigSave; DELETE FROM dbo.Params; \
             INSERT dbo.Config VALUES (N'existing', '4026-01-01T00:00:00.1234567', '4026-01-01T00:00:00.1234567', 0, 10001, @P1, 0); \
             INSERT dbo.ConfigSave VALUES (N'prior-stage', '4026-01-01', '4026-01-01', 0, 5, 0x7072696f72, 0); \
             INSERT dbo.Params VALUES (N'DynamicallyUpdated', '4026-01-01', '4026-01-01', 0, 1, 0x01, 0); \
             DELETE FROM tempdb.dbo.{};",
            ident(&self.database), ident(&self.stage)
        ), &[SqlParam::Binary(&vec![0x63; 10001])])?;
        let values = parts
            .iter()
            .map(|part| {
                vec![
                    SqlParam::Text(part.file_name),
                    SqlParam::U8(u8::from(part.requires_config_row)),
                    SqlParam::I64(part.data_size as i64),
                    SqlParam::I32(part.part_no),
                    SqlParam::Binary(part.bytes),
                ]
            })
            .collect::<Vec<_>>();
        let written = self.sql.client().unwrap().write_rows(
            &format!("tempdb.dbo.{}", ident(&self.stage)),
            &["FileName", "Kind", "DataSize", "PartNo", "BinaryData"],
            &values,
        )?;
        ensure!(written == parts.len() as u64, "incomplete test stage");
        Ok(())
    }

    fn body(&self, failure: bool) -> String {
        format!(
            "SET NOCOUNT ON; SET XACT_ABORT ON; USE {}; BEGIN TRAN; DELETE FROM dbo.ConfigSave; \
             INSERT dbo.ConfigSave SELECT FileName, CONVERT(datetime2(7),'4026-02-01'), CONVERT(datetime2(7),'4026-02-01'), \
             0, DataSize, BinaryData, PartNo FROM tempdb.dbo.{}; {} COMMIT;",
            ident(&self.database),
            ident(&self.stage),
            if failure {
                "THROW 55198, 'injected pre-commit failure', 1;"
            } else {
                ""
            }
        )
    }

    fn run(&self, script: &str) -> Result<()> {
        self.sql
            .client()
            .unwrap()
            .run_script(script, ScriptVariables::Refuse)
    }

    fn cleanup(&mut self) -> Result<()> {
        if self.created {
            self.execute(&format!(
                "USE master; IF OBJECT_ID(N'tempdb.dbo.{stage}', N'U') IS NOT NULL DROP TABLE tempdb.dbo.{stage}; \
                 ALTER DATABASE {database} SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE {database};",
                stage=ident(&self.stage), database=ident(&self.database)
            ), &[])?;
            self.created = false;
        }
        if self.directory.exists() {
            std::fs::remove_dir(&self.directory)?;
        }
        Ok(())
    }
}

/// The two native locale mappings observed in the native creation trace.
#[derive(Clone, Copy)]
enum NativeTestCollation {
    English,
    Russian,
}
impl NativeTestCollation {
    fn name(self) -> &'static str {
        match self {
            Self::English => "Latin1_General_CI_AS",
            Self::Russian => "Cyrillic_General_CI_AS",
        }
    }
    fn other(self) -> Self {
        match self {
            Self::English => Self::Russian,
            Self::Russian => Self::English,
        }
    }
}

#[test]
#[ignore = "requires explicit authorized SQL endpoint/login and F-drive task root"]
fn sql_bulk_stage_aligns_native_filename_collation_and_rejects_non_native_columns() {
    for collation in [NativeTestCollation::English, NativeTestCollation::Russian] {
        let mut scratch = Scratch::new_with_collation(Some(collation)).unwrap();
        let client = scratch.sql.client().unwrap();
        let db = ident(&scratch.database);
        let rows = client.query_rows(&format!("USE {db}; SELECT CONVERT(nvarchar(128),DATABASEPROPERTYEX(DB_NAME(),'Collation')), CONVERT(nvarchar(128),DATABASEPROPERTYEX('tempdb','Collation')), (SELECT collation_name FROM sys.columns WHERE object_id=OBJECT_ID(N'dbo.Config') AND name=N'FileName'), (SELECT collation_name FROM sys.columns WHERE object_id=OBJECT_ID(N'dbo.ConfigSave') AND name=N'FileName');"), &[]).unwrap();
        assert_eq!(rows.len(), 1);
        for at in [0, 2, 3] {
            assert_eq!(rows[0].values[at].to_text(), collation.name());
        }
        eprintln!(
            "native target collation={} tempdb={}",
            collation.name(),
            rows[0].values[1].to_text()
        );
        let bytes = [0x61, 0x62, 0x63];
        let parts = [PreparedPart {
            file_name: "EXISTING",
            requires_config_row: true,
            data_size: bytes.len(),
            part_no: 0,
            bytes: &bytes,
        }];
        let prepare_stable = |scratch: &Scratch| {
            scratch.reset(&parts).unwrap();
            scratch.execute(&format!("USE {db}; UPDATE dbo.Config SET Attributes=17 WHERE FileName=N'existing'; INSERT dbo.Config VALUES(N'root','4026-01-01','4026-01-01',0,1,0x01,0),(N'version','4026-01-01','4026-01-01',0,1,0x01,0);"), &[]).unwrap();
        };
        prepare_stable(&scratch);
        scratch
            .run(&build_bulk_stage_apply_body(
                &scratch.database,
                &scratch.stage,
                1,
                3,
                false,
            ))
            .unwrap();
        let saved=client.query_rows(&format!("USE {db}; SELECT FileName,Attributes,DataSize,PartNo,HASHBYTES('SHA2_256',BinaryData) FROM dbo.ConfigSave WHERE FileName=N'existing';"),&[]).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].values[0].to_text(), "EXISTING");
        assert_eq!(saved[0].values[1].to_text(), "17");
        assert_eq!(saved[0].values[2].to_text(), "3");
        assert_eq!(saved[0].values[3].to_text(), "0");
        assert_eq!(
            saved[0].values[4],
            crate::sql::SqlValue::Binary(Sha256::digest(bytes).to_vec())
        );
        // Recreate the same disposable tempdb table because the successful
        // stage consumes it. Deliberately break the target schema's measured
        // native column collation; the guard must refuse before replacing
        // the pre-existing ConfigSave bytes.
        scratch.execute(&format!("CREATE TABLE tempdb.dbo.{} (FileName nvarchar(128) NOT NULL, Kind tinyint NOT NULL, DataSize bigint NOT NULL, PartNo int NOT NULL, BinaryData varbinary(max) NOT NULL);", ident(&scratch.stage)),&[]).unwrap();
        prepare_stable(&scratch);
        scratch.execute(&format!("USE {db}; ALTER TABLE dbo.ConfigSave ALTER COLUMN FileName nvarchar(128) COLLATE {} NOT NULL;",collation.other().name()),&[]).unwrap();
        let before = scratch.record().unwrap();
        let error = scratch
            .run(&build_bulk_stage_apply_body(
                &scratch.database,
                &scratch.stage,
                1,
                3,
                false,
            ))
            .unwrap_err();
        assert!(
            format!("{error:#}")
                .contains("Config and ConfigSave FileName must have the native infobase collation")
        );
        assert_eq!(scratch.record().unwrap(), before);
        scratch.cleanup().unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!("task SQL cleanup failed: {error:#}");
        }
    }
}

#[test]
#[ignore = "requires explicit authorized SQL2019 login and a new F-drive task root"]
fn sql2019_full_parts_concurrent_state_rollback_and_success() {
    let mut scratch = Scratch::new().unwrap();
    let bytes = vec![0x78; 10001];
    let multi = vec![0x6d; 10003];
    let parts = [
        PreparedPart {
            file_name: "existing",
            requires_config_row: true,
            data_size: bytes.len(),
            part_no: 0,
            bytes: &bytes,
        },
        PreparedPart {
            file_name: "multipart",
            requires_config_row: false,
            data_size: multi.len(),
            part_no: 0,
            bytes: &multi[..8193],
        },
        PreparedPart {
            file_name: "multipart",
            requires_config_row: false,
            data_size: multi.len(),
            part_no: 1,
            bytes: &multi[8193..],
        },
    ];
    let client = scratch.sql.client().unwrap();
    let engine = client
        .query_rows(&engine_query(&scratch.database), &[])
        .unwrap();
    let engine = engine[0]
        .values
        .iter()
        .map(crate::sql::SqlValue::to_text)
        .collect::<Vec<_>>()
        .join("|");
    let version = require_engine(&engine).unwrap();
    assert!(
        version.starts_with("15."),
        "this control requires actual SQL2019, not a later engine"
    );
    let transport = client.query_rows(
        "SELECT net_transport, encrypt_option FROM sys.dm_exec_connections WHERE session_id = @@SPID", &[]
    ).unwrap();
    assert_eq!(transport[0].text(0).unwrap(), "TCP");
    assert_eq!(transport[0].text(1).unwrap(), "TRUE");
    println!("actual SQL2019 {version}; encrypted TCP; new disposable database");

    let mutations = [
        (
            "creation100ns",
            "UPDATE dbo.Config SET Creation = DATEADD(nanosecond, 100, Creation)",
        ),
        (
            "modified",
            "UPDATE dbo.Config SET Modified = DATEADD(second, 1, Modified)",
        ),
        ("attributes", "UPDATE dbo.Config SET Attributes = 1"),
        ("data-size", "UPDATE dbo.Config SET DataSize = DataSize + 1"),
        ("part-number", "UPDATE dbo.Config SET PartNo = 1"),
        ("name", "UPDATE dbo.Config SET FileName = N'changed-name'"),
        (
            "full-payload-tail",
            "UPDATE dbo.Config SET BinaryData = SUBSTRING(BinaryData, 1, 10000) + 0x64",
        ),
        ("removed-row", "DELETE FROM dbo.Config"),
        (
            "added-row",
            "INSERT dbo.Config SELECT N'extra', Creation, Modified, Attributes, DataSize, BinaryData, PartNo FROM dbo.Config",
        ),
        (
            "concurrent-stage",
            "INSERT dbo.ConfigSave SELECT N'other-stage', Creation, Modified, Attributes, DataSize, BinaryData, PartNo FROM dbo.ConfigSave",
        ),
        ("dynamic-params", "UPDATE dbo.Params SET BinaryData = 0x02"),
    ];
    for (case, mutation) in mutations {
        scratch.reset(&parts).unwrap();
        let captured = ImportSnapshot::parse(&scratch.record().unwrap()).unwrap();
        scratch
            .execute(
                &format!("USE {}; {mutation};", ident(&scratch.database)),
                &[],
            )
            .unwrap();
        let before = scratch.record().unwrap();
        let error = scratch
            .run(
                &captured
                    .protect(
                        &scratch.database,
                        &scratch.stage,
                        &parts,
                        &scratch.body(false),
                    )
                    .unwrap(),
            )
            .unwrap_err();
        assert!(format!("{error:#}").contains("55191"), "{case}: {error:#}");
        assert_eq!(
            scratch.record().unwrap(),
            before,
            "{case}: refusal changed target rows"
        );
        println!("PASS target CAS: {case}");
    }

    for (case, mutation) in [
        (
            "loaded-tail",
            "UPDATE {stage} SET BinaryData = SUBSTRING(BinaryData, 1, 10000) + 0x79 WHERE FileName=N'existing'",
        ),
        (
            "loaded-kind",
            "UPDATE {stage} SET Kind = 0 WHERE FileName=N'existing'",
        ),
        ("loaded-size", "UPDATE {stage} SET DataSize=DataSize+1"),
        ("loaded-part", "UPDATE {stage} SET PartNo=PartNo+1"),
        (
            "loaded-name",
            "UPDATE {stage} SET FileName=N'changed' WHERE FileName=N'existing'",
        ),
        (
            "loaded-name-padding",
            "UPDATE {stage} SET FileName=FileName+N' ' WHERE FileName=N'existing'",
        ),
        (
            "missing-part",
            "DELETE {stage} WHERE FileName=N'multipart' AND PartNo=1",
        ),
        (
            "duplicate-part",
            "INSERT {stage} SELECT * FROM {stage} WHERE FileName=N'existing'",
        ),
    ] {
        scratch.reset(&parts).unwrap();
        let before = scratch.record().unwrap();
        let captured = ImportSnapshot::parse(&before).unwrap();
        let mutation =
            mutation.replace("{stage}", &format!("tempdb.dbo.{}", ident(&scratch.stage)));
        scratch.execute(&mutation, &[]).unwrap();
        let error = scratch
            .run(
                &captured
                    .protect(
                        &scratch.database,
                        &scratch.stage,
                        &parts,
                        &scratch.body(false),
                    )
                    .unwrap(),
            )
            .unwrap_err();
        assert!(format!("{error:#}").contains("55192"), "{case}: {error:#}");
        assert_eq!(
            scratch.record().unwrap(),
            before,
            "{case}: loaded-part refusal changed target rows"
        );
        println!("PASS prepared parts: {case}");
    }

    scratch.reset(&parts).unwrap();
    let before = scratch.record().unwrap();
    let captured = ImportSnapshot::parse(&before).unwrap();
    let error = scratch
        .run(
            &captured
                .protect(
                    &scratch.database,
                    &scratch.stage,
                    &parts,
                    &scratch.body(true),
                )
                .unwrap(),
        )
        .unwrap_err();
    assert!(format!("{error:#}").contains("55198"), "{error:#}");
    assert_eq!(scratch.record().unwrap(), before);
    println!("PASS injected pre-COMMIT rollback");

    scratch.reset(&parts).unwrap();
    let before = scratch.record().unwrap();
    let captured = ImportSnapshot::parse(&before).unwrap();
    scratch.execute(&format!(
        "USE {}; EXEC(N'CREATE TRIGGER dbo.ibcmd572_corrupt ON dbo.ConfigSave AFTER INSERT AS BEGIN SET NOCOUNT ON; \
         UPDATE dbo.ConfigSave SET BinaryData=SUBSTRING(BinaryData,1,10000)+0x79 WHERE FileName=N''existing''; END');",
        ident(&scratch.database)
    ), &[]).unwrap();
    let error = scratch
        .run(
            &captured
                .protect(
                    &scratch.database,
                    &scratch.stage,
                    &parts,
                    &scratch.body(false),
                )
                .unwrap(),
        )
        .unwrap_err();
    assert!(format!("{error:#}").contains("55193"), "{error:#}");
    assert_eq!(scratch.record().unwrap(), before);
    scratch
        .execute(
            &format!(
                "USE {}; DROP TRIGGER dbo.ibcmd572_corrupt;",
                ident(&scratch.database)
            ),
            &[],
        )
        .unwrap();
    println!("PASS post-copy full-payload verification and rollback");

    scratch.reset(&parts).unwrap();
    let captured = ImportSnapshot::parse(&scratch.record().unwrap()).unwrap();
    let published = captured
        .protect(
            &scratch.database,
            &scratch.stage,
            &parts,
            &scratch.body(false),
        )
        .unwrap();
    scratch.run(&published).unwrap();
    let actual = scratch.sql.client().unwrap().query_rows(
        &format!("USE {}; SELECT FileName, PartNo, DataSize, BinaryData FROM dbo.ConfigSave ORDER BY FileName, PartNo", ident(&scratch.database)), &[]
    ).unwrap();
    assert_eq!(actual.len(), parts.len());
    for (row, expected) in actual.iter().zip(parts.iter()) {
        assert_eq!(row.text(0).unwrap(), expected.file_name);
        assert_eq!(row.i64(1).unwrap(), i64::from(expected.part_no));
        assert_eq!(row.i64(2).unwrap(), expected.data_size as i64);
        assert_eq!(row.binary(3).unwrap(), expected.bytes);
    }
    println!("PASS complete long and multipart publication");
    scratch.cleanup().unwrap();
    println!("PASS exact task database and temporary-table cleanup");
}
