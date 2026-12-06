//! The shared held PostgreSQL snapshot owns the reset transaction.
use anyhow::{Context, Result, bail, ensure};

use crate::{
    snapshot::postgres::{self, LockedSnapshot},
    sql::postgres::{PgClient, PgConnection, TransactionStatus, query_on_with_tag},
};

/// The measured blank database DDL in
/// docs/apply/evidence/native-create-8.3.27/ddl-postgres.sql owns the seven
/// represented columns of the single relation to be deleted. Other
/// ordinary core relations are only read, never rewritten.
const ADMISSION: &str = r#"
WITH expected(num, name, ns, ty, rendered) AS (
    VALUES
       (1,'filename','public','mvarchar','mvarchar(128)'),
       (2,'creation','pg_catalog','timestamp','timestamp without time zone'),
       (3,'modified','pg_catalog','timestamp','timestamp without time zone'),
       (4,'attributes','pg_catalog','int4','integer'),
       (5,'datasize','pg_catalog','int8','bigint'),
       (6,'binarydata','pg_catalog','bytea','bytea'),
       (7,'partno','pg_catalog','int4','integer')
), actual AS (
    SELECT a.attnum::pg_catalog.int4 AS num, a.attname::pg_catalog.text AS name,
       n.nspname::pg_catalog.text AS ns, t.typname::pg_catalog.text AS ty,
       CASE WHEN n.nspname='public' AND t.typname='mvarchar'
         THEN pg_catalog.replace(pg_catalog.format_type(a.atttypid,a.atttypmod),'public.','')
         ELSE pg_catalog.format_type(a.atttypid,a.atttypmod) END AS rendered
    FROM pg_catalog.pg_attribute a
    JOIN pg_catalog.pg_type t ON t.oid=a.atttypid
    JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace
    WHERE a.attrelid='public.configsave'::pg_catalog.regclass AND a.attnum>0
      AND a.attnotnull AND NOT a.attisdropped AND NOT a.atthasdef
      AND a.attidentity='' AND a.attgenerated=''
)
SELECT
    (SELECT pg_catalog.count(*)=7 FROM pg_catalog.pg_attribute a
      WHERE a.attrelid='public.configsave'::pg_catalog.regclass AND a.attnum>0)
    AND EXISTS(SELECT 1 FROM pg_catalog.pg_class
      WHERE oid='public.configsave'::pg_catalog.regclass AND relkind='r' AND relpersistence='p')
    AND NOT EXISTS (SELECT * FROM actual EXCEPT SELECT * FROM expected)
    AND NOT EXISTS (SELECT * FROM expected EXCEPT SELECT * FROM actual)
    AND (SELECT pg_catalog.count(*)=1 AND pg_catalog.bool_and(indisprimary AND indisunique
      AND indisvalid AND indisready AND indislive AND indpred IS NULL
      AND indexprs IS NULL AND indnatts=2 AND indnkeyatts=2 AND indkey::pg_catalog.text='1 7')
      FROM pg_catalog.pg_index WHERE indrelid='public.configsave'::pg_catalog.regclass)
    AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_trigger
      WHERE tgrelid='public.configsave'::pg_catalog.regclass AND tgenabled<>'D')
    AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE contype='f'
      AND (conrelid='public.configsave'::pg_catalog.regclass OR confrelid='public.configsave'::pg_catalog.regclass))
    AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_rewrite WHERE ev_class='public.configsave'::pg_catalog.regclass)
"#;

fn checked_query(
    connection: &mut PgConnection,
    statement: &str,
    expected: &str,
    each: &mut dyn FnMut(Vec<Option<Vec<u8>>>) -> Result<()>,
) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "reset requires a held PostgreSQL transaction"
    );
    let marker = connection
        .transaction_marker()
        .context("reset transaction identity missing")?;
    let tags = connection.query_with_tags(statement, each)?;
    ensure!(
        tags == [expected]
            && connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL reset statement completion not confirmed ({expected})"
    );
    Ok(())
}

fn require_stage_layout(connection: &mut PgConnection) -> Result<()> {
    ensure!(
        connection.transaction_status() == Some(TransactionStatus::InTransaction),
        "reset requires a held PostgreSQL transaction"
    );
    let marker = connection
        .transaction_marker()
        .context("reset transaction identity missing")?;
    let mut observed = false;
    let (_, tag) = query_on_with_tag(connection, ADMISSION, &[], &mut |row| {
        ensure!(
            !observed && row.values.len() == 1 && row.i64(0)? == 1,
            "reset requires the measured ordinary ConfigSave layout without deletion side effects"
        );
        observed = true;
        Ok(())
    })?;
    ensure!(
        observed
            && tag.as_deref() == Some("SELECT 1")
            && connection.transaction_status() == Some(TransactionStatus::InTransaction)
            && connection.transaction_marker() == Some(marker),
        "PostgreSQL reset layout observation not confirmed"
    );
    Ok(())
}

pub fn reset(client: &PgClient) -> Result<usize> {
    client.with_session(reset_connection)
}

fn reset_connection(connection: &mut PgConnection) -> Result<usize> {
    let mut transaction = LockedSnapshot::begin(connection)?;
    let count = super::admit(transaction.snapshot())?;
    // The shared snapshot locked all six core tables before its first read.
    // It excludes filtered and inherited relations; this admission verifies
    // the complete physical shape of the only relation that can be deleted.
    checked_query(
        transaction.connection(),
        "SET LOCAL search_path=pg_catalog,public",
        "SET",
        &mut |_| bail!("unexpected reset search-path row"),
    )?;
    require_stage_layout(transaction.connection())?;
    crate::cancel::check()?;
    if count != 0 {
        checked_query(
            transaction.connection(),
            "DELETE FROM ONLY public.configsave",
            &format!("DELETE {count}"),
            &mut |_| bail!("unexpected reset DELETE result row"),
        )?;
    }
    transaction.commit(|connection, before| {
        let after = postgres::read(connection)?;
        super::require_retained(before, &after)?;
        require_stage_layout(connection)
    })?;
    Ok(count)
}
