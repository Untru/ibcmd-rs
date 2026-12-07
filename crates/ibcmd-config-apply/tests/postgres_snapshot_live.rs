//! Explicit live evidence on a disposable clone, never a production database.
//! Run with --ignored and IBCMD_RS_PG_TEST_SERVER / IBCMD_RS_PG_TEST_DATABASE.
use std::sync::{Arc, atomic::AtomicBool};

use anyhow::{Result, bail, ensure};
use ibcmd_config_apply::snapshot::postgres::{LockedSnapshot, read};
use ibcmd_restructure::{
    postgres::{Renderer, Value},
    schema::{Column, SqlType},
};
use ibcmd_sql::sql::postgres::{PgClient, PgConnection, PgTarget, TransactionStatus};

struct AppTable {
    target: PgTarget,
    name: String,
    pending: bool,
}

impl AppTable {
    fn qualified(&self) -> String {
        format!("public.\"{}\"", self.name)
    }

    fn cleanup(&mut self) -> Result<()> {
        if !self.pending {
            return Ok(());
        }
        let mut connection = PgConnection::connect(&self.target)?;
        let relation = self.qualified();
        ensure!(
            connection
                .query_with_tags(&format!("DROP TABLE IF EXISTS {relation}"), &mut |_| bail!(
                    "unexpected drop row"
                ))?
                == ["DROP TABLE"]
        );
        let mut absent = Vec::new();
        ensure!(
            connection.query_with_tags(
                &format!("SELECT pg_catalog.to_regclass('{relation}') IS NULL"),
                &mut |row| {
                    absent.push(row);
                    Ok(())
                }
            )? == ["SELECT 1"]
        );
        ensure!(absent == [vec![Some(b"t".to_vec())]]);
        ensure!(connection.transaction_status() == Some(TransactionStatus::Idle));
        self.pending = false;
        Ok(())
    }
}

impl Drop for AppTable {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!(
                "owned PostgreSQL test relation {} cleanup unconfirmed: {error:#}",
                self.name
            );
        }
    }
}

#[test]
#[ignore = "requires an explicitly selected disposable PostgreSQL infobase clone"]
fn locked_snapshot_preserves_headers_and_rolls_back_every_unpublished_path() -> Result<()> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        std::env::var("IBCMD_RS_PG_TEST_PASSWORD").ok().as_deref(),
    )?;
    ensure!(
        matches!(target.host.as_str(), "127.0.0.1" | "localhost" | "::1"),
        "snapshot live verification requires a local disposable PostgreSQL clone"
    );
    ensure!(
        !matches!(
            target.database.as_str(),
            "" | "postgres" | "template0" | "template1"
        ),
        "snapshot live verification requires an explicitly selected disposable database"
    );
    let client = PgClient::new(target.clone());
    let baseline = client.with_session(read)?;
    baseline.validate()?;
    let before = baseline.fingerprint()?;
    ensure!(!baseline.active.is_empty() && !baseline.params.is_empty());

    client.with_session(|connection| {
        let renderer = Renderer::new(63)?;
        for (ty, text, expected) in [
            (SqlType::NVarChar(1), "😀", "😀"),
            (SqlType::NChar(1), "😀", "😀"),
            (SqlType::NVarChar(2), "😀a", "😀a"),
            (SqlType::NChar(2), "😀", "😀 "),
            (SqlType::NChar(2), "", "  "),
            (SqlType::NVarChar(2), "e\u{301}", "e\u{301}"),
        ] {
            let column = Column {
                name: "_Text".into(),
                sql_type: ty,
                nullable: false,
                identity: false,
            };
            let expression = renderer.value(&column, Value::Text(text))?;
            let mut values = Vec::new();
            connection.query(&format!("SELECT ({expression})::text"), &mut |row| {
                values.push(row[0].clone());
                Ok(())
            })?;
            ensure!(values == [Some(expected.as_bytes().to_vec())]);
        }
        for ty in [SqlType::NChar(1), SqlType::NVarChar(1)] {
            let column = Column {
                name: "_Text".into(),
                sql_type: ty,
                nullable: false,
                identity: false,
            };
            for text in ["😀a", "e\u{301}", "ab", "a "] {
                ensure!(renderer.value(&column, Value::Text(text)).is_err());
            }
        }
        Ok(())
    })?;

    let mut application_table = AppTable {
        target: target.clone(),
        name: format!("_ibcmd865_{}", uuid::Uuid::new_v4().simple()),
        pending: false,
    };
    let application = application_table.qualified();
    client.with_session(|connection| {
        let mut limits = Vec::new();
        connection.query(
            "SELECT pg_catalog.current_setting('max_identifier_length')",
            &mut |row| {
                limits.push(row);
                Ok(())
            },
        )?;
        let [row] = limits.as_slice() else {
            bail!("missing local identifier bound")
        };
        let [Some(length)] = row.as_slice() else {
            bail!("invalid local identifier bound")
        };
        ensure!(application_table.name.len() <= std::str::from_utf8(length)?.parse::<usize>()?);
        connection.query(
            &format!("CREATE TABLE {application} (value integer NOT NULL)"),
            &mut |_| Ok(()),
        )
    })?;
    application_table.pending = true;
    client.with_session(|connection| {
        connection.query(
            &format!("INSERT INTO {application} VALUES (1)"),
            &mut |_| Ok(()),
        )?;
        let mut writer = PgConnection::connect(&target)?;
        writer.query(
            &format!("BEGIN; UPDATE {application} SET value=2"),
            &mut |_| Ok(()),
        )?;
        ensure!(
            LockedSnapshot::begin_with_lockset(connection, &[&application_table.name]).is_err()
        );
        ensure!(connection.transaction_status() == Some(TransactionStatus::Idle));
        writer.query("COMMIT", &mut |_| Ok(()))?;
        let mut transaction =
            LockedSnapshot::begin_with_lockset(connection, &[&application_table.name])?;
        transaction.require_locked(&application_table.name)?;
        ensure!(
            transaction
                .require_locked(&application_table.name.to_ascii_uppercase())
                .is_err()
        );
        ensure!(transaction.require_locked("_not_initially_locked").is_err());
        ensure!(transaction.locked_relations().len() == 7);
        let mut values = Vec::new();
        transaction.connection().query(
            &format!("SELECT value FROM {application}"),
            &mut |row| {
                values.push(row[0].clone());
                Ok(())
            },
        )?;
        ensure!(
            values == [Some(b"2".to_vec())],
            "full-lock snapshot missed the last committed application write"
        );
        transaction.commit(|connection, old| {
            ensure!(read(connection)?.fingerprint()? == old.fingerprint()?);
            Ok(())
        })
    })?;

    let mutations = [
        "UPDATE public.config SET filename=(filename::text || ' ')::public.mvarchar WHERE filename=(SELECT filename FROM public.config ORDER BY filename LIMIT 1)",
        "UPDATE public.config SET partno=partno+1 WHERE filename=(SELECT filename FROM public.config ORDER BY filename LIMIT 1)",
        "UPDATE public.config SET attributes=-1 WHERE filename=(SELECT filename FROM public.config ORDER BY filename LIMIT 1)",
        "UPDATE public.config SET creation=creation+INTERVAL '0.000001 second' WHERE filename=(SELECT filename FROM public.config ORDER BY filename LIMIT 1)",
        "UPDATE public.config SET modified=modified+INTERVAL '0.000001 second' WHERE filename=(SELECT filename FROM public.config ORDER BY filename LIMIT 1)",
        "UPDATE public.config SET datasize=datasize+1 WHERE filename=(SELECT filename FROM public.config ORDER BY filename LIMIT 1)",
        "UPDATE public.config SET binarydata=set_byte(binarydata,0,get_byte(binarydata,0)#1) WHERE filename=(SELECT filename FROM public.config WHERE octet_length(binarydata)>0 ORDER BY filename LIMIT 1)",
        "INSERT INTO public.params SELECT 'ibcmd817-drift'::public.mvarchar,creation,modified,attributes,datasize,binarydata,partno FROM public.params WHERE partno=0 ORDER BY filename LIMIT 1",
        "UPDATE public.files SET attributes=attributes#1 WHERE filename=(SELECT filename FROM public.files ORDER BY filename LIMIT 1)",
        "INSERT INTO public.configsave SELECT filename,creation,modified,attributes,datasize,binarydata,partno FROM public.config WHERE partno=0 ORDER BY filename LIMIT 1",
        "UPDATE public.dbschema SET serializeddata=serializeddata || decode('00','hex')",
        "UPDATE public.schemastorage SET status=200 WHERE schemaid=0",
        "UPDATE public.schemastorage SET newgencreated=newgencreated || decode('00','hex') WHERE schemaid=0",
        "UPDATE public.schemastorage SET currentschema=currentschema || decode('00','hex') WHERE schemaid=0",
        "UPDATE public.schemastorage SET newgendropped=newgendropped || decode('00','hex') WHERE schemaid=0",
        "INSERT INTO public.schemastorage SELECT 817,status,currentschema,newgencreated,newgendropped FROM public.schemastorage WHERE schemaid=0",
    ];
    for mutation in mutations {
        client.with_session(|connection| {
            let mut transaction = LockedSnapshot::begin(connection)?;
            ensure!(transaction.snapshot().fingerprint()? == before);
            transaction.require_preimage(&baseline)?;
            transaction.connection().query(mutation, &mut |_| Ok(()))?;
            ensure!(
                transaction.require_preimage(&baseline).is_err(),
                "accepted drift: {mutation}"
            );
            Ok(()) // no commit: rollback all six tables
        })?;
        ensure!(client.with_session(read)?.fingerprint()? == before);
    }

    client.with_session(|connection| {
        let mut transaction = LockedSnapshot::begin(connection)?;
        transaction.connection().query(
            "UPDATE public.params SET attributes=attributes#1",
            &mut |_| Ok(()),
        )?;
        ensure!(
            transaction
                .commit(|_, _| bail!("postcondition refused"))
                .is_err()
        );
        ensure!(connection.transaction_status() == Some(TransactionStatus::Idle));
        Ok(())
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);

    client.with_session(|connection| {
        let mut transaction = LockedSnapshot::begin(connection)?;
        transaction.connection().query(
            "UPDATE public.params SET attributes=attributes#1",
            &mut |_| Ok(()),
        )?;
        let _scope = ibcmd_cancel::scope(Arc::new(AtomicBool::new(true)));
        ensure!(
            transaction
                .commit(|_, _| panic!("cancelled transaction must not run verification"))
                .is_err()
        );
        ensure!(connection.transaction_status() == Some(TransactionStatus::Idle));
        Ok(())
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);

    client.with_session(|connection| {
        let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<()> {
            let mut transaction = LockedSnapshot::begin(connection)?;
            transaction.connection().query(
                "UPDATE public.params SET attributes=attributes#1",
                &mut |_| Ok(()),
            )?;
            transaction.commit(|_, _| panic!("postcondition panic"))
        }));
        ensure!(unwind.is_err());
        ensure!(connection.transaction_status() == Some(TransactionStatus::Idle));
        Ok(())
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);

    client.with_session(|connection| {
        let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<()> {
            let mut transaction = LockedSnapshot::begin(connection)?;
            transaction.connection().query(
                "UPDATE public.params SET attributes=attributes#1",
                &mut |_| Ok(()),
            )?;
            transaction
                .connection()
                .query("SELECT generate_series(1,10000)", &mut |_| {
                    panic!("undrained row panic")
                })
        }));
        ensure!(unwind.is_err());
        ensure!(connection.transaction_status().is_none());
        ensure!(connection.query("SELECT 1", &mut |_| Ok(())).is_err());
        Ok(())
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);

    client.with_session(|connection| {
        connection.query("BEGIN", &mut |_| Ok(()))?;
        ensure!(LockedSnapshot::begin(connection).is_err());
        ensure!(connection.transaction_status() == Some(TransactionStatus::InTransaction));
        connection.query("ROLLBACK", &mut |_| Ok(()))
    })?;

    client.with_session(|connection| {
        let mut transaction = LockedSnapshot::begin(connection)?;
        transaction.connection().query(
            "UPDATE public.params SET attributes=attributes#1",
            &mut |_| Ok(()),
        )?;
        ensure!(
            transaction
                .connection()
                .query("SELECT 1/0", &mut |_| Ok(()))
                .is_err()
        );
        ensure!(
            transaction
                .commit(|_, _| panic!("failed transaction must not run verification"))
                .is_err()
        );
        ensure!(connection.transaction_status() == Some(TransactionStatus::Idle));
        Ok(())
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);

    client.with_session(|connection| {
        let mut transaction = LockedSnapshot::begin(connection)?;
        transaction.connection().query(
            "UPDATE public.params SET attributes=attributes#1",
            &mut |_| Ok(()),
        )?;
        transaction.connection().disconnect();
        drop(transaction);
        ensure!(connection.transaction_status().is_none());
        Ok(())
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);

    client.with_session(|connection| {
        let transaction = LockedSnapshot::begin(connection)?;
        let mut competitor = PgConnection::connect(&target)?;
        competitor.query("BEGIN", &mut |_| Ok(()))?;
        ensure!(
            competitor
                .query(
                    "LOCK TABLE public.config IN ROW EXCLUSIVE MODE NOWAIT",
                    &mut |_| Ok(())
                )
                .is_err()
        );
        competitor.query("ROLLBACK", &mut |_| Ok(()))?;
        transaction.commit(|connection, original| {
            ensure!(read(connection)?.fingerprint()? == original.fingerprint()?);
            Ok(())
        })
    })?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    application_table.cleanup()?;
    eprintln!(
        "PostgreSQL snapshot: 16 physical drift cases refused; postcondition, cancellation, verification/undrained panic, nesting, SQL failure, disconnect, competing writer, application-write lock ordering, Unicode bounds and checked no-op commit passed"
    );
    Ok(())
}
