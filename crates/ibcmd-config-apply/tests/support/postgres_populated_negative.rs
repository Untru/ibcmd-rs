use super::*;

pub(super) fn environment() -> Result<(PgClient, Options)> {
    let client = PgClient::new(PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?);
    let profile = match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
        "83" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("explicit profile required"),
    };
    Ok((
        client,
        Options {
            bootstrap: BootstrapOptions {
                profile,
                ..Default::default()
            },
            recovery_root: std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
                .unwrap()
                .into(),
            rehearse: false,
        },
    ))
}
pub(super) fn query(client: &PgClient, sql: &str) -> Result<()> {
    client.with_session(|c| c.query(sql, &mut |_| Ok(())))
}
pub(super) fn catalogs(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c| {
        let mut out=Vec::new();
        query_on(c,"SELECT json_build_object('schema',n.nspname,'name',c.relname,'oid',c.oid::bigint,'rowtype',c.reltype::bigint,'filenode',c.relfilenode::bigint,'owner',c.relowner,'acl',c.relacl,'options',c.reloptions,'comment',obj_description(c.oid,'pg_class'))::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname NOT LIKE 'pg_%' AND n.nspname<>'information_schema' ORDER BY n.nspname,c.relname",&[],&mut |mut r|{out.push(r.take_text(0)?);Ok(())})?;
        query_on(c,"SELECT json_build_object('schema',n.nspname,'type',row_to_json(t),'comment',obj_description(t.oid,'pg_type'))::text FROM pg_type t JOIN pg_namespace n ON n.oid=t.typnamespace WHERE n.nspname NOT LIKE 'pg_%' AND n.nspname<>'information_schema' ORDER BY n.nspname,t.typname",&[],&mut |mut r|{out.push(r.take_text(0)?);Ok(())})?;
        Ok(out)
    })
}
pub(super) fn fingerprint(client: &PgClient) -> Result<[u8; 32]> {
    client.with_session(|c| ibcmd_config_apply::snapshot::postgres::read(c)?.fingerprint())
}

#[test]
#[ignore = "requires an explicitly selected disposable populated S1 PostgreSQL stage"]
fn rehearsal_and_late_server_error_restore_exact_original_generation() -> Result<()> {
    let (client, mut options) = environment()?;
    seed(&client)?;
    query(
        &client,
        "CREATE TABLE public.ibcmd_populated_control(id integer NOT NULL); INSERT INTO public.ibcmd_populated_control VALUES(71)",
    )?;
    let before = identity(&client)?;
    let metadata = catalogs(&client)?;
    let source = fingerprint(&client)?;
    options.rehearse = true;
    let rehearsal = postgres_apply::apply(&client, &options)?;
    ensure!(rehearsal.rehearsal && !rehearsal.executed && rehearsal.rebuilt_tables > 0);
    ensure!(
        identity(&client)? == before
            && catalogs(&client)? == metadata
            && fingerprint(&client)? == source
    );
    ensure!(postgres_apply::recover(&client, rehearsal.recovery_dir.as_ref().unwrap()).is_err());
    query(
        &client,
        "ALTER TABLE public.params ADD CONSTRAINT ibcmd_populated_late_failure CHECK(attributes=12345) NOT VALID",
    )?;
    options.rehearse = false;
    let failed = postgres_apply::apply(&client, &options);
    ensure!(
        failed
            .as_ref()
            .err()
            .is_some_and(|e| format!("{e:#}").contains("ibcmd_populated_late_failure")),
        "wrong late-server failure: {failed:?}"
    );
    query(
        &client,
        "ALTER TABLE public.params DROP CONSTRAINT ibcmd_populated_late_failure",
    )?;
    ensure!(
        identity(&client)? == before
            && catalogs(&client)? == metadata
            && fingerprint(&client)? == source
    );
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable populated S1 PostgreSQL stage and drift case"]
fn postimage_drift_refuses_recovery_without_mutation() -> Result<()> {
    let (client, options) = environment()?;
    seed(&client)?;
    let report = postgres_apply::apply(&client, &options)?;
    let artifact = report.recovery_dir.as_ref().unwrap();
    let case = std::env::var("IBCMD_RS_PG_POPULATED_DRIFT")?;
    let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    match case.as_str() {
        "public-same-value" => query(
            &client,
            "UPDATE public._reference53 SET _fld55=_fld55 WHERE _code='000000001'",
        )?,
        "retained-same-value" => query(
            &client,
            &format!(
                "UPDATE {}._reference53 SET _fld55=_fld55 WHERE _code='000000001'",
                quote(report.retained_generation.as_ref().unwrap())
            ),
        )?,
        "retained-type-comment" => {
            let post: serde_json::Value = serde_json::from_reader(std::fs::File::open(
                artifact.join("populated-postimage.json"),
            )?)?;
            let index = post["retained"][0]["index_types"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["reltype"].as_i64().is_some_and(|n| n > 0))
                .unwrap();
            query(
                &client,
                &format!(
                    "COMMENT ON TYPE public.{} IS 'owned retained type drift'",
                    quote(index["row"]["catalog"]["typname"].as_str().unwrap())
                ),
            )?;
        }
        "artifact-output" => {
            let p = artifact.join("manifest.json");
            let mut value: serde_json::Value = serde_json::from_reader(std::fs::File::open(&p)?)?;
            let byte = value["output_fingerprint"][0].as_u64().unwrap();
            value["output_fingerprint"][0] = (byte ^ 1).into();
            serde_json::to_writer(std::fs::File::create(p)?, &value)?;
        }
        "public-definition" => query(
            &client,
            "COMMENT ON TABLE public._reference53 IS 'post-publication definition drift'",
        )?,
        "public-replacement" => query(
            &client,
            "ALTER TABLE public._reference53 RENAME TO ibcmd_populated_replaced; CREATE TABLE public._reference53(LIKE public.ibcmd_populated_replaced INCLUDING ALL)",
        )?,
        _ => anyhow::bail!("unknown explicit drift case"),
    }
    let before = identity(&client)?;
    let metadata = catalogs(&client)?;
    let source = fingerprint(&client)?;
    ensure!(
        postgres_apply::recover(&client, artifact).is_err(),
        "stale populated recovery was admitted"
    );
    if case != "public-same-value" {
        ensure!(
            postgres_apply::finalize(&client, artifact).is_err(),
            "altered original generation was finalized"
        );
    }
    ensure!(
        identity(&client)? == before
            && catalogs(&client)? == metadata
            && fingerprint(&client)? == source
    );
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable populated S1 PostgreSQL stage"]
fn finalize_preserves_committed_public_dml_and_mvcc() -> Result<()> {
    let (client, options) = environment()?;
    seed(&client)?;
    query(
        &client,
        "CREATE TABLE public.ibcmd_populated_control(id integer NOT NULL); INSERT INTO public.ibcmd_populated_control VALUES(71)",
    )?;
    let report = postgres_apply::apply(&client, &options)?;
    let artifact = report.recovery_dir.as_ref().unwrap();
    query(
        &client,
        "UPDATE public._reference53 SET _fld55=_fld55 WHERE _code='000000001'; UPDATE public._reference53 SET _fld55='Gamma' WHERE _code='000000002'; UPDATE public.ibcmd_populated_control SET id=72; INSERT INTO public.ibcmd_populated_control VALUES(73)",
    )?;
    let before = identity(&client)?;
    let control=client.with_session(|c| {let mut r=Vec::new();query_on(c,"SELECT row_to_json(t)::text,xmin::text,ctid::text FROM public.ibcmd_populated_control t ORDER BY id",&[],&mut |mut row| {r.push((row.take_text(0)?,row.take_text(1)?,row.take_text(2)?));Ok(())})?;Ok(r)})?;
    ensure!(postgres_apply::recover(&client, artifact).is_err());
    postgres_apply::finalize(&client, artifact)?;
    ensure!(
        identity(&client)? == before,
        "finalize changed committed public records or MVCC"
    );
    client.with_session(|c| {let mut r=Vec::new();query_on(c,"SELECT row_to_json(t)::text,xmin::text,ctid::text FROM public.ibcmd_populated_control t ORDER BY id",&[],&mut |mut row| {r.push((row.take_text(0)?,row.take_text(1)?,row.take_text(2)?));Ok(())})?;ensure!(r==control,"finalize changed unrelated public DML");Ok(())})?;
    ensure!(postgres_apply::recover(&client, artifact).is_err());
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable populated S1 PostgreSQL stage"]
fn finalization_server_dependency_failure_preserves_both_generations() -> Result<()> {
    let (client, options) = environment()?;
    seed(&client)?;
    let original = identity(&client)?;
    let original_source = fingerprint(&client)?;
    let report = postgres_apply::apply(&client, &options)?;
    let artifact = report.recovery_dir.as_ref().unwrap();
    let retained = report
        .retained_generation
        .as_ref()
        .unwrap()
        .replace('"', "\"\"");
    query(
        &client,
        &format!(
            "CREATE SCHEMA ibcmd_populated_blocker; CREATE VIEW ibcmd_populated_blocker.saved AS SELECT _idrref FROM \"{retained}\"._reference53"
        ),
    )?;
    let before = identity(&client)?;
    let definitions = catalogs(&client)?;
    let source = fingerprint(&client)?;
    let failure = postgres_apply::finalize(&client, artifact);
    ensure!(
        failure.as_ref().err().is_some_and(|e| {
            let error = format!("{e:#}");
            error.contains("2BP01") && error.contains(&retained)
        }),
        "wrong finalization dependency failure: {failure:?}"
    );
    ensure!(
        identity(&client)? == before
            && catalogs(&client)? == definitions
            && fingerprint(&client)? == source,
        "failed finalization changed a generation"
    );
    query(
        &client,
        "DROP VIEW ibcmd_populated_blocker.saved; DROP SCHEMA ibcmd_populated_blocker RESTRICT",
    )?;
    postgres_apply::recover(&client, artifact)?;
    ensure!(
        identity(&client)? == original && fingerprint(&client)? == original_source,
        "failed finalization damaged exact recovery"
    );
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected owned clone and resident destructive-operation case"]
fn late_global_event_hook_cannot_mutate_unrelated_schema() -> Result<()> {
    let (client, options) = environment()?;
    seed(&client)?;
    query(
        &client,
        "CREATE SCHEMA ibcmd_populated_external; CREATE TABLE ibcmd_populated_external.control(id integer NOT NULL); INSERT INTO ibcmd_populated_external.control VALUES(1)",
    )?;
    let report = postgres_apply::apply(&client, &options)?;
    query(
        &client,
        "CREATE FUNCTION ibcmd_populated_external.drop_callback() RETURNS event_trigger LANGUAGE plpgsql AS $$BEGIN NULL; END$$; CREATE EVENT TRIGGER ibcmd_populated_callback ON sql_drop EXECUTE FUNCTION ibcmd_populated_external.drop_callback()",
    )?;
    let public = identity(&client)?;
    let metadata = catalogs(&client)?;
    let source = fingerprint(&client)?;
    let external = external_rows(&client)?;
    let operation = std::env::var("IBCMD_RS_PG_POPULATED_RESIDENT_OPERATION")?;
    let artifact = report.recovery_dir.as_ref().unwrap();
    let attempt = match operation.as_str() {
        "recover" => postgres_apply::recover(&client, artifact),
        "finalize" => postgres_apply::finalize(&client, artifact),
        _ => anyhow::bail!("explicit resident operation required"),
    };
    let after = external_rows(&client)?;
    serde_json::to_writer(
        std::fs::File::create(options.recovery_root.join("global-hook-observation.json"))?,
        &serde_json::json!({"operation":operation,"operation_succeeded":attempt.is_ok(),"before":external,"after":after}),
    )?;
    ensure!(
        attempt.is_err(),
        "destructive resident operation admitted an unmeasured global DDL hook"
    );
    ensure!(
        format!("{:#}", attempt.unwrap_err()).contains("event trigger"),
        "wrong global hook refusal"
    );
    ensure!(
        public == identity(&client)?
            && metadata == catalogs(&client)?
            && source == fingerprint(&client)?
            && external == after,
        "global hook refusal changed a generation or unrelated schema"
    );
    Ok(())
}

fn external_rows(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c| {let mut rows=Vec::new();query_on(c,"SELECT json_build_object('data',row_to_json(t),'xmin',xmin::text,'ctid',ctid::text)::text FROM ibcmd_populated_external.control t ORDER BY id",&[],&mut |mut r|{rows.push(r.take_text(0)?);Ok(())})?;Ok(rows)})
}
