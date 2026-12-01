//! Exact physical identifiers in an explicitly selected disposable stage clone.
use anyhow::{Result, ensure};
use ibcmd_config_apply::{
    postgres_apply::{self, Options},
    snapshot::postgres::{LockedSnapshot, read},
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::postgres::{PgClient, PgConnection, PgTarget, query_on};

fn values(client: &PgClient) -> Result<Vec<i64>> {
    client.with_session(|connection| {
        let mut values = Vec::new();
        for sql in [
            "SELECT id FROM public.ibcmd817_case",
            "SELECT id FROM public.\"IBCMD817_CASE\"",
            "SELECT id FROM public.\"MiXeD\"\"quoted.table\"",
        ] {
            query_on(connection, sql, &[], &mut |row| {
                values.push(row.i64(0)?);
                Ok(())
            })?;
        }
        Ok(values)
    })
}

#[test]
#[ignore = "requires an explicitly selected disposable unapplied PostgreSQL clone"]
fn physical_case_aliases_keep_distinct_locks_digests_rows_and_recovery() -> Result<()> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target.clone());
    client.with_session(|connection| connection.query("CREATE TABLE public.ibcmd817_case(id integer); INSERT INTO public.ibcmd817_case VALUES(1); CREATE TABLE public.\"IBCMD817_CASE\"(id integer); INSERT INTO public.\"IBCMD817_CASE\" VALUES(10)", &mut |_| Ok(())))?;
    let source = client.with_session(read)?;
    ensure!(source.validate()?.is_first_application());
    let before = source.fingerprint()?;
    let profile = if std::env::var("IBCMD_RS_PG_TEST_PROFILE")? == "83" {
        BootstrapProfile::Platform83
    } else {
        BootstrapProfile::Platform85
    };
    let options = Options {
        bootstrap: BootstrapOptions {
            profile,
            ..Default::default()
        },
        recovery_root: std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
            .unwrap()
            .into(),
        rehearse: false,
    };

    let mut writer = PgConnection::connect(&target)?;
    let mut inventory = Vec::new();
    client.with_session(|connection| query_on(connection, "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN ('r','p','f','v','m')", &[], &mut |mut row| {inventory.push(row.take_text(0)?); Ok(())}))?;
    writer.query(
        "CREATE TABLE public.\"LateInventoryTable\"(id integer)",
        &mut |_| Ok(()),
    )?;
    let refs = inventory.iter().map(String::as_str).collect::<Vec<_>>();
    let refused = client.with_session(|connection| {
        Ok(
            match LockedSnapshot::begin_with_full_inventory(connection, &refs) {
                Err(error) => format!("{error:#}"),
                Ok(_) => String::new(),
            },
        )
    });
    writer.query("DROP TABLE public.\"LateInventoryTable\"", &mut |_| Ok(()))?;
    ensure!(
        refused?.contains("relation inventory changed before configuration snapshot"),
        "stale complete inventory must be refused before configuration reads"
    );
    ensure!(client.with_session(read)?.fingerprint()? == before);
    writer.query(
        "BEGIN; UPDATE public.\"IBCMD817_CASE\" SET id=11",
        &mut |_| Ok(()),
    )?;
    if let Some(cli) = std::env::var_os("IBCMD_RS_PG_TEST_CLI") {
        let platform = if profile == BootstrapProfile::Platform83 {
            "8.3.27.2214"
        } else {
            "8.5.1.1150"
        };
        let output = std::process::Command::new(cli)
            .env("PATH", "")
            .args([
                "infobase",
                "config",
                "apply",
                "--dbms=PostgreSQL",
                "--dynamic=disable",
                &format!("--db-server={}", std::env::var("IBCMD_RS_PG_TEST_SERVER")?),
                &format!("--db-name={}", std::env::var("IBCMD_RS_PG_TEST_DATABASE")?),
                &format!("--db-user={}", std::env::var("IBCMD_RS_PG_TEST_USER")?),
                &format!("--platform={platform}"),
            ])
            .output()?;
        ensure!(
            !output.status.success()
                && String::from_utf8_lossy(&output.stderr).contains("IBCMD817_CASE"),
            "CLI must refuse the exact uppercase table writer: {output:?}"
        );
    }
    let rejected = postgres_apply::apply(&client, &options);
    writer.query("ROLLBACK", &mut |_| Ok(()))?;
    ensure!(
        rejected
            .as_ref()
            .err()
            .is_some_and(|error| format!("{error:#}").contains("IBCMD817_CASE")),
        "uppercase writer must prevent apply before publication: {rejected:?}"
    );
    ensure!(client.with_session(read)?.fingerprint()? == before);
    client.with_session(|connection| connection.query("CREATE TABLE public.\"MiXeD\"\"quoted.table\"(id integer); INSERT INTO public.\"MiXeD\"\"quoted.table\" VALUES(99)", &mut |_| Ok(())))?;
    ensure!(values(&client)? == [1, 10, 99]);
    client.with_session(|connection| {
        let lock = LockedSnapshot::begin_with_lockset(
            connection,
            &["ibcmd817_case", "IBCMD817_CASE", "MiXeD\"quoted.table"],
        )?;
        for name in ["ibcmd817_case", "IBCMD817_CASE", "MiXeD\"quoted.table"] {
            lock.require_locked(name)?;
        }
        ensure!(lock.require_locked("IbCmD817_CASE").is_err());
        Ok(())
    })?;
    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed);
    ensure!(values(&client)? == [1, 10, 99]);
    let artifact = applied.recovery_dir.as_ref().unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(artifact.join("manifest.json"))?)?;
    let tables = manifest["preserved"].as_array().unwrap();
    let lower = tables
        .iter()
        .find(|row| row["name"] == "ibcmd817_case")
        .unwrap();
    let upper = tables
        .iter()
        .find(|row| row["name"] == "IBCMD817_CASE")
        .unwrap();
    ensure!(
        lower["rows"] == 1 && upper["rows"] == 1 && lower["digest"] != upper["digest"],
        "distinct physical tables were aliased in the recovery preimages"
    );
    ensure!(
        tables
            .iter()
            .any(|row| row["name"] == "MiXeD\"quoted.table")
    );
    ensure!(postgres_apply::apply(&client, &options)?.nothing_to_apply);
    let after = client.with_session(read)?.fingerprint()?;

    writer.query(
        "BEGIN; UPDATE public.\"IBCMD817_CASE\" SET id=11",
        &mut |_| Ok(()),
    )?;
    let rejected = postgres_apply::recover(&client, artifact);
    writer.query("ROLLBACK", &mut |_| Ok(()))?;
    ensure!(
        rejected
            .as_ref()
            .err()
            .is_some_and(|error| format!("{error:#}").contains("IBCMD817_CASE")),
        "uppercase writer must prevent recovery: {rejected:?}"
    );
    ensure!(client.with_session(read)?.fingerprint()? == after);
    writer.query("UPDATE public.\"IBCMD817_CASE\" SET id=12", &mut |_| Ok(()))?;
    ensure!(
        postgres_apply::recover(&client, artifact).is_err(),
        "uppercase drift was not bound by recovery"
    );
    ensure!(values(&client)? == [1, 12, 99]);
    ensure!(client.with_session(read)?.fingerprint()? == after);
    writer.query("UPDATE public.\"IBCMD817_CASE\" SET id=10", &mut |_| Ok(()))?;
    postgres_apply::recover(&client, artifact)?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    ensure!(values(&client)? == [1, 10, 99]);
    eprintln!(
        "exact physical case: apply/recovery lock refusal, distinct digests, escaped identifier, preserved rows and exact restoration passed; artifact {}",
        artifact.display()
    );
    Ok(())
}
