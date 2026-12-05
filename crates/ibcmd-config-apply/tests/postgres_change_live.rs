//! Explicit disposable applied42/staged43 backend evidence, not a native oracle.
use anyhow::{Result, ensure};
use ibcmd_config_apply::{
    postgres_apply::{self, Options},
    snapshot::postgres::read,
};
use ibcmd_restructure::{
    names::{DbNames, next_number},
    service_cache::DB_NAMES_EXTENSION_PREFIX,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::{
    SqlParam,
    postgres::{PgClient, PgConnection, PgTarget, query_on},
};
#[path = "support/pg_recovery_fault.rs"]
mod recovery_fault;

fn query(client: &PgClient, sql: &str) -> Result<()> {
    client.with_session(|c| c.query(sql, &mut |_| Ok(())))
}
fn fingerprint(client: &PgClient) -> Result<[u8; 32]> {
    client.with_session(read)?.fingerprint()
}
fn controls(client: &PgClient) -> Result<Vec<i64>> {
    client.with_session(|c| {
        let mut out = Vec::new();
        for sql in [
            "SELECT id FROM public.ibcmd817_change_control",
            "SELECT id FROM public.\"IBCMD817_CHANGE_CONTROL\"",
        ] {
            query_on(c, sql, &[], &mut |row| {
                out.push(row.i64(0)?);
                Ok(())
            })?;
        }
        Ok(out)
    })
}

#[test]
#[ignore = "requires an explicitly selected owned applied42/staged43 PostgreSQL clone"]
fn existing_body_publication_binds_real_facts_and_recovers_atomically() -> Result<()> {
    let db = std::env::var("IBCMD_RS_PG_TEST_DATABASE")?;
    let user = std::env::var("IBCMD_RS_PG_TEST_USER")?;
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &db,
        Some(&user),
        None,
    )?;
    let client = PgClient::new(target.clone());
    query(
        &client,
        "CREATE TABLE public.ibcmd817_change_control(id integer NOT NULL); INSERT INTO public.ibcmd817_change_control VALUES(1); CREATE TABLE public.\"IBCMD817_CHANGE_CONTROL\"(id integer NOT NULL); INSERT INTO public.\"IBCMD817_CHANGE_CONTROL\" VALUES(10)",
    )?;
    let source = client.with_session(read)?;
    ensure!(!source.validate()?.is_first_application());
    ensure!(!source.staged.is_empty());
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
    ensure!(rehearsal.rehearsal && !rehearsal.executed);
    ensure!(fingerprint(&client)? == before && controls(&client)? == [1, 10]);
    options.rehearse = false;
    let mut writer = PgConnection::connect(&target)?;
    writer.query(
        "BEGIN; UPDATE public.\"IBCMD817_CHANGE_CONTROL\" SET id=11",
        &mut |_| Ok(()),
    )?;
    let refused = postgres_apply::apply(&client, &options);
    writer.query("ROLLBACK", &mut |_| Ok(()))?;
    ensure!(refused.is_err());
    ensure!(fingerprint(&client)? == before);

    // Real DBNames allocations, in main and extension books, cannot be replaced
    // by a caller-supplied false registration flag.
    let original = source
        .params
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case("DBNames") && r.part == 0)
        .unwrap();
    ensure!(
        source
            .params
            .iter()
            .filter(|r| r.name.eq_ignore_ascii_case("DBNames"))
            .count()
            == 1,
        "synthetic book fixture must have one part"
    );
    let mut book = DbNames::parse_row(&original.bytes)?;
    let number = next_number([&book]);
    book.append(&uuid::Uuid::new_v4().to_string(), "Node", number)?;
    let with_node = book.to_row()?;
    client.with_session(|c|query_on(c,"UPDATE public.params SET binarydata=$1,datasize=$2 WHERE filename::text='DBNames' AND partno=0",&[SqlParam::Binary(&with_node),SqlParam::I64(i64::try_from(with_node.len())?)],&mut |_|Ok(())))?;
    let changed = fingerprint(&client)?;
    let refused = postgres_apply::apply(&client, &options);
    client.with_session(|c|query_on(c,"UPDATE public.params SET binarydata=$1,datasize=$2 WHERE filename::text='DBNames' AND partno=0",&[SqlParam::Binary(&original.bytes),SqlParam::I64(i64::try_from(original.data_size)?)],&mut |_|Ok(())))?;
    ensure!(refused.is_err());
    ensure!(changed != before && fingerprint(&client)? == before);
    let ext_name = format!("{DB_NAMES_EXTENSION_PREFIX}{}", uuid::Uuid::new_v4());
    client.with_session(|c|query_on(c,"INSERT INTO public.params(filename,creation,modified,attributes,datasize,binarydata,partno) VALUES($1::public.mvarchar(128),LOCALTIMESTAMP,LOCALTIMESTAMP,0,$2,$3,0)",&[SqlParam::Text(&ext_name),SqlParam::I64(i64::try_from(with_node.len())?),SqlParam::Binary(&with_node)],&mut |_|Ok(())))?;
    let refused = postgres_apply::apply(&client, &options);
    client.with_session(|c| {
        query_on(
            c,
            "DELETE FROM public.params WHERE filename::text=$1",
            &[SqlParam::Text(&ext_name)],
            &mut |_| Ok(()),
        )
    })?;
    ensure!(refused.is_err());
    ensure!(fingerprint(&client)? == before);
    // A clean-room presence witness exercises actual registration-table reads;
    // it is not a claim of native registration-record format parity.
    query(
        &client,
        "CREATE TABLE public._configchngr(id integer NOT NULL); INSERT INTO public._configchngr VALUES(1)",
    )?;
    let refused = postgres_apply::apply(&client, &options);
    query(&client, "DROP TABLE public._configchngr")?;
    ensure!(refused.is_err());
    ensure!(fingerprint(&client)? == before);

    query(
        &client,
        "ALTER TABLE public.params ADD CONSTRAINT ibcmd817_body_failure CHECK(attributes=12345) NOT VALID",
    )?;
    let failed = postgres_apply::apply(&client, &options);
    query(
        &client,
        "ALTER TABLE public.params DROP CONSTRAINT ibcmd817_body_failure",
    )?;
    ensure!(
        failed
            .as_ref()
            .err()
            .is_some_and(|e| format!("{e:#}").contains("ibcmd817_body_failure")),
        "expected actual server failure after configuration writes: {failed:?}"
    );
    ensure!(fingerprint(&client)? == before && controls(&client)? == [1, 10]);

    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed && applied.created_tables == 0);
    let artifact = applied.recovery_dir.as_ref().unwrap();
    let output = client.with_session(read)?;
    output.validate()?;
    ensure!(output.staged.is_empty());
    for row in source
        .staged
        .iter()
        .filter(|r| !r.name.eq_ignore_ascii_case("deleted"))
    {
        ensure!(
            output.active.iter().any(|actual| actual == row),
            "published staged row/header changed"
        );
    }
    ensure!(
        source.params == output.params
            && source.published_schema == output.published_schema
            && source.schema_storage == output.schema_storage
    );
    let after = output.fingerprint()?;
    ensure!(postgres_apply::apply(&client, &options)?.nothing_to_apply);
    ensure!(fingerprint(&client)? == after && controls(&client)? == [1, 10]);
    query(
        &client,
        "ALTER TABLE public.config ADD CONSTRAINT ibcmd817_layout_drift CHECK(attributes<>12345) NOT VALID",
    )?;
    let refused = postgres_apply::recover(&client, artifact);
    query(
        &client,
        "ALTER TABLE public.config DROP CONSTRAINT ibcmd817_layout_drift",
    )?;
    ensure!(refused.is_err());
    ensure!(fingerprint(&client)? == after);
    query(&client, "UPDATE public.ibcmd817_change_control SET id=2")?;
    ensure!(postgres_apply::recover(&client, artifact).is_err());
    query(&client, "UPDATE public.ibcmd817_change_control SET id=1")?;
    ensure!(fingerprint(&client)? == after);
    recovery_fault::interrupted_recovery(&target, artifact)?;
    ensure!(fingerprint(&client)? == after && controls(&client)? == [1, 10]);
    postgres_apply::recover(&client, artifact)?;
    ensure!(fingerprint(&client)? == before && controls(&client)? == [1, 10]);
    eprintln!(
        "existing PostgreSQL body: rehearsal, exact writer lock, genuine main/ext Node and registration facts, late SQL failure rollback, staged headers, repeat, physical/data drift, real mid-recovery disconnect and exact restoration passed; artifact {}",
        artifact.display()
    );
    Ok(())
}
