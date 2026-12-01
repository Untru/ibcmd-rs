//! Explicit first-apply/repeat/rehearse/recover evidence on an own-created
//! disposable database containing a complete, unapplied synthetic stage.
use anyhow::{Result, ensure};
#[path = "support/pg_recovery_fault.rs"]
mod recovery_fault;
use ibcmd_config_apply::{
    postgres_apply::{self, Options},
    snapshot::postgres::read,
};
use ibcmd_restructure::{
    postgres::{Renderer, Value},
    schema::{DbSchema, SqlType, physical_tables},
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::postgres::{PgClient, PgTarget};

fn tables(bytes: &[u8]) -> Result<Vec<ibcmd_restructure::schema::PhysicalTable>> {
    let schema = DbSchema::parse(bytes)?;
    let mut tables = Vec::new();
    for position in 0..schema.len() {
        tables.extend(physical_tables(&schema.view(position)?)?);
    }
    Ok(tables)
}

#[test]
#[ignore = "requires a disposable own-created PostgreSQL database with an unapplied stage"]
fn first_apply_rehearse_repeat_failure_and_exact_recovery() -> Result<()> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target.clone());
    let source = client.with_session(read)?;
    ensure!(source.validate()?.is_first_application());
    let before = source.fingerprint()?;
    let profile = if std::env::var("IBCMD_RS_PG_TEST_PROFILE")? == "83" {
        BootstrapProfile::Platform83
    } else {
        BootstrapProfile::Platform85
    };
    let mut options = Options {
        bootstrap: BootstrapOptions {
            profile,
            ..Default::default()
        },
        recovery_root: std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
            .unwrap()
            .into(),
        rehearse: true,
    };
    let rehearsal = postgres_apply::apply(&client, &options)?;
    ensure!(rehearsal.rehearsal && !rehearsal.executed && !rehearsal.nothing_to_apply);
    ensure!(client.with_session(read)?.fingerprint()? == before);
    ensure!(postgres_apply::recover(&client, rehearsal.recovery_dir.as_ref().unwrap()).is_err());

    // The constraint is deliberately NOT VALID: it permits the preexisting
    // fixture but forces a real server error after configuration writes when
    // Params is copied. No test hook or fake backend supplies this failure.
    client.with_session(|c| c.query("ALTER TABLE public.params ADD CONSTRAINT ibcmd817_failure CHECK(attributes=12345) NOT VALID", &mut |_| Ok(())))?;
    options.rehearse = false;
    let failed = postgres_apply::apply(&client, &options);
    client.with_session(|c| {
        c.query(
            "ALTER TABLE public.params DROP CONSTRAINT ibcmd817_failure",
            &mut |_| Ok(()),
        )
    })?;
    ensure!(
        failed
            .as_ref()
            .err()
            .is_some_and(|error| format!("{error:#}").contains("ibcmd817_failure")),
        "expected the injected server constraint failure while writing Params: {failed:?}"
    );
    ensure!(client.with_session(read)?.fingerprint()? == before);

    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed && !applied.nothing_to_apply);
    let output = client.with_session(read)?;
    ensure!(output.staged.is_empty() && !output.active.is_empty());
    output.validate()?;
    let after = output.fingerprint()?;
    let repeat = postgres_apply::apply(&client, &options)?;
    ensure!(repeat.nothing_to_apply && !repeat.executed);
    ensure!(client.with_session(read)?.fingerprint()? == after);

    client.with_session(|c| {
        c.query(
            "UPDATE public.files SET attributes=attributes#1",
            &mut |_| Ok(()),
        )
    })?;
    ensure!(postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap()).is_err());
    client.with_session(|c| {
        c.query(
            "UPDATE public.files SET attributes=attributes#1",
            &mut |_| Ok(()),
        )
    })?;
    let old_names = tables(&source.published_schema)?
        .into_iter()
        .map(|t| t.name)
        .collect::<std::collections::BTreeSet<_>>();
    let new_table = tables(&output.published_schema)?
        .into_iter()
        .find(|t| !old_names.contains(&t.name));
    if let Some(table) = new_table {
        // A physical test sentinel is enough to prove recovery cannot delete
        // a new application record. No claim about logical 1C record validity.
        let renderer = Renderer::new(63)?;
        let columns = table
            .columns
            .iter()
            .map(|c| renderer.identifier(&c.name))
            .collect::<Result<Vec<_>>>()?
            .join(",");
        let values = table
            .columns
            .iter()
            .map(|column| {
                let bytes = match column.sql_type {
                    SqlType::Binary(n) => vec![0; n as usize],
                    SqlType::Reference => vec![0; 16],
                    SqlType::TableKey => vec![0; 4],
                    _ => Vec::new(),
                };
                let value = if column.nullable {
                    Value::Null
                } else {
                    match column.sql_type {
                        SqlType::Boolean => Value::Boolean(false),
                        SqlType::Binary(_)
                        | SqlType::Reference
                        | SqlType::TableKey
                        | SqlType::VarBinary(_)
                        | SqlType::VarBinaryMax => Value::Binary(&bytes),
                        SqlType::Numeric(_, _)
                        | SqlType::Int
                        | SqlType::BigInt
                        | SqlType::Timestamp => Value::Integer(0),
                        SqlType::NChar(_) | SqlType::NVarChar(_) | SqlType::NVarCharMax => {
                            Value::Text("")
                        }
                        SqlType::DateTime2 => Value::DateTime {
                            year: 1,
                            month: 1,
                            day: 1,
                            hour: 0,
                            minute: 0,
                            second: 0,
                            year_offset: 2000,
                        },
                    }
                };
                renderer.value(column, value)
            })
            .collect::<Result<Vec<_>>>()?
            .join(",");
        let name = renderer.identifier(&table.name)?;
        client.with_session(|c| {
            c.query(
                &format!("INSERT INTO public.{name} ({columns}) VALUES ({values})"),
                &mut |_| Ok(()),
            )
        })?;
        let rejected = postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap());
        client.with_session(|c| c.query(&format!("DELETE FROM public.{name}"), &mut |_| Ok(())))?;
        ensure!(rejected.is_err(), "recovery deleted new application data");
        ensure!(client.with_session(read)?.fingerprint()? == after);
    }
    let pack = applied.recovery_dir.as_ref().unwrap().join("rows.pack");
    let saved = std::fs::read(&pack)?;
    let mut damaged = saved.clone();
    damaged[0] ^= 1;
    std::fs::write(&pack, damaged)?;
    let rejected = postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap());
    std::fs::write(&pack, saved)?;
    ensure!(rejected.is_err(), "corrupt recovery pack was accepted");
    ensure!(client.with_session(read)?.fingerprint()? == after);
    // Late physical changes are refused before writes, even when the row
    // fingerprint is unchanged. The separate disconnect then tests rollback
    // after real DROP TABLE / Config restoration work.
    client.with_session(|c| c.query("ALTER TABLE public.configsave ADD CONSTRAINT ibcmd817_recovery_failure CHECK(attributes=12345) NOT VALID", &mut |_| Ok(())))?;
    let failed_recovery = postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap());
    client.with_session(|c| {
        c.query(
            "ALTER TABLE public.configsave DROP CONSTRAINT ibcmd817_recovery_failure",
            &mut |_| Ok(()),
        )
    })?;
    ensure!(
        failed_recovery
            .as_ref()
            .err()
            .is_some_and(|error| format!("{error:#}").contains("core physical definitions changed")),
        "expected physical drift refusal before recovery: {failed_recovery:?}"
    );
    ensure!(client.with_session(read)?.fingerprint()? == after);
    recovery_fault::interrupted_recovery(&target, applied.recovery_dir.as_ref().unwrap())?;
    ensure!(client.with_session(read)?.fingerprint()? == after);
    postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap())?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    eprintln!(
        "own PostgreSQL first apply: rehearse, actual SQL failure rollback, publication, repeat, drift refusal and exact recovery passed; created {} tables",
        applied.created_tables
    );
    Ok(())
}
