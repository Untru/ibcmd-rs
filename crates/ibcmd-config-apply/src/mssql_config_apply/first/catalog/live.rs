//! Opt-in defensive contract checks on an independently owned SQL database.
use super::*;
use crate::{
    sql::{ScriptVariables, SqlExec, SqlOptions},
    test_scratch::TestScratch,
};
use std::fs;
struct Database {
    sql: SqlExec,
    name: String,
    _scratch: TestScratch,
}
impl Drop for Database {
    fn drop(&mut self) {
        let _ = self.sql.client().unwrap().execute(
            &format!("DROP DATABASE {}", quote_ident(&self.name).unwrap()),
            &[],
        );
    }
}
fn database() -> Database {
    let sql = SqlExec::from_options(SqlOptions {
        trust_server_certificate: true,
        ..SqlOptions::integrated("localhost", None)
    })
    .unwrap();
    let name = format!("ibcmd_rs_seed_recovery_{}", uuid::Uuid::new_v4().simple());
    let scratch = TestScratch::adopt(std::env::temp_dir().join(&name));
    fs::create_dir(&scratch).unwrap();
    let data = quote_string(&scratch.join("database.mdf").display().to_string());
    let log = quote_string(&scratch.join("database.ldf").display().to_string());
    sql.client().unwrap().execute(&format!("CREATE DATABASE {} ON PRIMARY(NAME=N'{name}',FILENAME=N'{data}') LOG ON(NAME=N'{name}_log',FILENAME=N'{log}')",quote_ident(&name).unwrap()),&[]).unwrap();
    Database {
        sql,
        name,
        _scratch: scratch,
    }
}

#[test]
#[ignore = "requires an owned disposable MSSQL database on localhost"]
fn transaction_catalog_is_stable_and_rejects_benign_persistent_metadata_drift() {
    let db = database();
    let client = db.sql.client().unwrap();
    let use_db = format!("USE {};", quote_ident(&db.name).unwrap());
    let mut captured = None;
    let receipt=client.run_script_with_precommit(&format!("{use_db}BEGIN TRAN; CREATE TABLE dbo.ProofTable(id binary(16) NOT NULL, ordinal numeric(10,0) NOT NULL); CREATE UNIQUE CLUSTERED INDEX ProofPK ON dbo.ProofTable(id); CREATE UNIQUE INDEX ProofOrder ON dbo.ProofTable(ordinal,id); INSERT dbo.ProofTable VALUES(0x00112233445566778899AABBCCDDEEFF,0);"),ScriptVariables::Refuse,&mut |session|{
        let state=session.query_rows("SELECT XACT_STATE(),@@TRANCOUNT,@@SPID,DB_ID(),(SELECT COUNT_BIG(*) FROM dbo.ProofTable WITH(TABLOCKX,HOLDLOCK))",&[])?;
        assert_eq!(state.len(),1);assert_eq!(state[0].i64(0)?,1);assert_eq!(state[0].i64(1)?,1);assert_eq!(state[0].i64(4)?,1);
        captured=Some((GeneratedProof::capture(session,vec!["ProofTable".into()])?,state[0].i64(2)?,state[0].i64(3)?)); Ok(())
    }).unwrap();
    let (proof, session, database) = captured.unwrap();
    assert_eq!(
        (receipt.session_id, receipt.database_id),
        (session, database)
    );
    let check = format!(
        "{use_db}SET XACT_ABORT ON; BEGIN TRY BEGIN TRAN; DECLARE @touch bigint; SELECT @touch=COUNT_BIG(*) FROM dbo.ProofTable WITH(TABLOCKX,HOLDLOCK); {} COMMIT; END TRY BEGIN CATCH IF @@TRANCOUNT>0 ROLLBACK; THROW; END CATCH;",
        proof.guard_sql()
    );
    client.run_script(&check, ScriptVariables::Refuse).unwrap();
    client
        .query_rows(
            &format!(
                "{use_db}{}",
                callback_admission(&["ProofTable".into()]).unwrap()
            ),
            &[],
        )
        .unwrap();
    client.run_script(&format!("{use_db}\nGO\nCREATE TRIGGER dbo.BenignCoreCallback ON dbo.ProofTable AFTER INSERT AS RETURN;"),ScriptVariables::Refuse).unwrap();
    assert!(
        client
            .query_rows(
                &format!(
                    "{use_db}{}",
                    callback_admission(&["ProofTable".into()]).unwrap()
                ),
                &[]
            )
            .is_err()
    );
    client
        .execute(
            &format!("{use_db}DROP TRIGGER dbo.BenignCoreCallback;"),
            &[],
        )
        .unwrap();
    // Trigger create/drop changes table modify_date; the independent checks
    // below deliberately capture a new complete transaction-held witness.
    let mut next = None;
    client.run_script_with_precommit(&format!("{use_db}BEGIN TRAN; DECLARE @t bigint; SELECT @t=COUNT_BIG(*) FROM dbo.ProofTable WITH(TABLOCKX,HOLDLOCK);"),ScriptVariables::Refuse,&mut |s|{next=Some(GeneratedProof::capture(s,vec!["ProofTable".into()])?);Ok(())}).unwrap();
    let proof = next.unwrap();
    let check = format!(
        "{use_db}SET XACT_ABORT ON; BEGIN TRY BEGIN TRAN; DECLARE @touch bigint; SELECT @touch=COUNT_BIG(*) FROM dbo.ProofTable WITH(TABLOCKX,HOLDLOCK); {} COMMIT; END TRY BEGIN CATCH IF @@TRANCOUNT>0 ROLLBACK; THROW; END CATCH;",
        proof.guard_sql()
    );
    let values=client.query_rows(&format!("{use_db}SELECT CONVERT(varchar(32),id,2),CONVERT(varchar(20),ordinal) FROM dbo.ProofTable ORDER BY ordinal"),&[]).unwrap();
    for (level, name) in [
        ("", "table"),
        (" ,@level2type=N'COLUMN',@level2name=N'ordinal'", "column"),
        (" ,@level2type=N'INDEX',@level2name=N'ProofOrder'", "index"),
    ] {
        client.execute(&format!("{use_db}EXEC sys.sp_addextendedproperty @name=N'proof',@value=N'benign contract annotation',@level0type=N'SCHEMA',@level0name=N'dbo',@level1type=N'TABLE',@level1name=N'ProofTable'{level};"),&[]).unwrap();
        let error = client
            .run_script(&check, ScriptVariables::Refuse)
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("complete catalog definition changed"),
            "{name}: {error:#}"
        );
        let current=client.query_rows(&format!("{use_db}SELECT CONVERT(varchar(32),id,2),CONVERT(varchar(20),ordinal) FROM dbo.ProofTable ORDER BY ordinal"),&[]).unwrap();
        assert_eq!(format!("{current:?}"), format!("{values:?}"));
        client.execute(&format!("{use_db}EXEC sys.sp_dropextendedproperty @name=N'proof',@level0type=N'SCHEMA',@level0name=N'dbo',@level1type=N'TABLE',@level1name=N'ProofTable'{level};"),&[]).unwrap();
        client.run_script(&check, ScriptVariables::Refuse).unwrap();
    }
    client
        .execute(
            &format!("{use_db}ALTER TABLE dbo.ProofTable ADD BenignColumn int NULL;"),
            &[],
        )
        .unwrap();
    assert!(client.run_script(&check, ScriptVariables::Refuse).is_err());
}

#[test]
#[ignore = "requires an owned disposable MSSQL database on localhost"]
fn callback_failure_rolls_back_ordinary_owned_work_before_commit() {
    let db = database();
    let client = db.sql.client().unwrap();
    let use_db = format!("USE {};", quote_ident(&db.name).unwrap());
    let error=client.run_script_with_precommit(&format!("{use_db}BEGIN TRAN; CREATE TABLE dbo.CallbackProof(id int); INSERT dbo.CallbackProof VALUES(1);"),ScriptVariables::Refuse,&mut |session|{
        let rows=session.query_rows("SELECT COUNT_BIG(*) FROM dbo.CallbackProof",&[])?; assert_eq!(rows[0].i64(0)?,1); anyhow::bail!("durable artifact callback contract refusal")
    }).unwrap_err();
    assert!(
        format!("{error:#}").contains("transaction rolled back before COMMIT"),
        "{error:#}"
    );
    let rows = client
        .query_rows(
            &format!("{use_db}SELECT COUNT_BIG(*) FROM sys.tables WHERE name=N'CallbackProof'"),
            &[],
        )
        .unwrap();
    assert_eq!(rows[0].i64(0).unwrap(), 0);
}
