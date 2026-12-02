//! Explicitly selected disposable clean-room native S1 stage; candidate is own.
use anyhow::{Result, ensure};
use ibcmd_config_apply::{
    postgres_apply::{self, Options},
    snapshot::postgres::read,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::postgres::{PgClient, PgTarget, query_on};

fn client() -> Result<PgClient> {
    Ok(PgClient::new(PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?))
}
fn options() -> Result<Options> {
    Ok(Options {
        bootstrap: BootstrapOptions {
            profile: match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
                "83" => BootstrapProfile::Platform83,
                "85" => BootstrapProfile::Platform85,
                _ => anyhow::bail!("explicit profile required"),
            },
            ..Default::default()
        },
        recovery_root: std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
            .unwrap()
            .into(),
        rehearse: false,
    })
}
fn facts(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c| {
        let mut facts=Vec::new();
        query_on(c,"SELECT json_build_object('type',row_to_json(t),'schema',n.nspname,'comment',obj_description(t.oid,'pg_type'),'labels',(SELECT json_agg(row_to_json(s) ORDER BY s.provider) FROM pg_seclabel s WHERE s.classoid='pg_type'::regclass AND s.objoid=t.oid))::text FROM pg_type t JOIN pg_namespace n ON n.oid=t.typnamespace WHERE n.nspname='public' ORDER BY t.oid",&[],&mut |mut r|{facts.push(r.take_text(0)?);Ok(())})?;
        Ok(facts)
    })
}
fn sql(client: &PgClient, sql: &str) -> Result<()> {
    client.with_session(|c| c.query(sql, &mut |_| Ok(())))
}

// PostgreSQL permits an ordinary index to depend on an extension without
// making the index an extension member. Dropping the index removes this link.
fn index_extension_dependencies(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c| {
        let mut values = Vec::new();
        query_on(c,"SELECT row_to_json(d)::text FROM pg_depend d JOIN pg_class k ON k.oid=d.objid JOIN pg_namespace n ON n.oid=k.relnamespace WHERE d.classid='pg_class'::regclass AND d.refclassid='pg_extension'::regclass AND n.nspname='public' AND k.relkind='i' ORDER BY d.objid,d.objsubid,d.refobjid,d.refobjsubid,d.deptype",&[],&mut |mut row|{values.push(row.take_text(0)?);Ok(())})?;
        Ok(values)
    })
}

fn catalogs(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c| {
        let mut values=Vec::new();
        query_on(c,"SELECT json_build_object('oid',c.oid::bigint,'name',c.relname,'owner',c.relowner,'replica',c.relreplident,'options',c.reloptions,'comment',obj_description(c.oid,'pg_class'),'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.classoid='pg_class'::regclass AND s.objoid=c.oid AND s.objsubid=0),'columns',(SELECT json_agg(json_build_object('name',a.attname,'comment',col_description(c.oid,a.attnum),'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.classoid='pg_class'::regclass AND s.objoid=c.oid AND s.objsubid=a.attnum)) ORDER BY a.attnum) FROM pg_attribute a WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped))::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' ORDER BY c.oid",&[],&mut |mut row|{values.push(row.take_text(0)?);Ok(())})?;
        Ok(values)
    })
}

#[test]
#[ignore = "requires an explicitly selected disposable genuine empty S1 PostgreSQL stage"]
fn index_type_source_extras_are_refused_without_publication() -> Result<()> {
    let client = client()?;
    let options = options()?;
    let case = std::env::var("IBCMD_RS_PG_INDEX_TYPE_CASE")?;
    let sql_text = match case.as_str() {
        "row-comment" => "COMMENT ON TYPE public._reference53_2 IS 'owned source row annotation'",
        "array-comment" => {
            "COMMENT ON TYPE public.__reference53_2 IS 'owned source array annotation'"
        }
        "displaced-array" => {
            "CREATE TYPE public.__reference53_2 AS (collision integer); DROP TYPE public.__reference53_2"
        }
        "extension-dependency" => "ALTER INDEX public._reference53_2 DEPENDS ON EXTENSION plpgsql",
        _ => anyhow::bail!("unknown index type fixture case"),
    };
    sql(&client, sql_text)?;
    let before = facts(&client)?;
    let dependencies = index_extension_dependencies(&client)?;
    if case == "extension-dependency" {
        ensure!(
            !dependencies.is_empty(),
            "fixture index dependency was not established"
        );
    }
    let source = client.with_session(|c| read(c)?.fingerprint())?;
    let result = postgres_apply::apply(&client, &options);
    ensure!(
        result.is_err(),
        "unsafe index type source was published: {case}"
    );
    let error = format!("{:#}", result.unwrap_err());
    ensure!(
        error.contains(if case == "displaced-array" {
            "index type persistent name"
        } else {
            "unrepresented PostgreSQL physical properties"
        }),
        "wrong refusal: {error}"
    );
    ensure!(
        facts(&client)? == before,
        "index type facts changed after refused apply"
    );
    ensure!(
        client.with_session(|c| read(c)?.fingerprint())? == source,
        "configuration changed after refused apply"
    );
    ensure!(index_extension_dependencies(&client)? == dependencies);
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable genuine empty S1 PostgreSQL stage"]
fn index_type_postimage_change_prevents_recovery() -> Result<()> {
    let client = client()?;
    let options = options()?;
    let report = postgres_apply::apply(&client, &options)?;
    ensure!(report.executed && report.rebuilt_tables > 0);
    let case = std::env::var("IBCMD_RS_PG_INDEX_TYPE_CASE")?;
    sql(
        &client,
        match case.as_str() {
            "row-comment" => "COMMENT ON TYPE public._reference53_2 IS 'new public row annotation'",
            "array-comment" => {
                "COMMENT ON TYPE public.__reference53_2 IS 'new public array annotation'"
            }
            "displaced-array" => {
                "CREATE TYPE public.__reference53_2 AS (collision integer); DROP TYPE public.__reference53_2"
            }
            "extension-dependency" => {
                "ALTER INDEX public._reference53_2 DEPENDS ON EXTENSION plpgsql"
            }
            _ => anyhow::bail!("unknown postimage fixture case"),
        },
    )?;
    let before = facts(&client)?;
    let dependencies = index_extension_dependencies(&client)?;
    if case == "extension-dependency" {
        ensure!(
            !dependencies.is_empty(),
            "fixture index dependency was not established"
        );
    }
    let source = client.with_session(|c| read(c)?.fingerprint())?;
    let result = postgres_apply::recover(&client, report.recovery_dir.as_ref().unwrap());
    ensure!(
        result.is_err(),
        "index type postimage mutation was discarded during recovery"
    );
    let error = format!("{:#}", result.unwrap_err());
    ensure!(
        error.contains("changed preserved table"),
        "wrong recovery refusal: {error}"
    );
    ensure!(facts(&client)? == before);
    ensure!(client.with_session(|c| read(c)?.fingerprint())? == source);
    ensure!(index_extension_dependencies(&client)? == dependencies);
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable own-created first S1 PostgreSQL stage"]
fn first_index_type_postimage_change_prevents_recovery() -> Result<()> {
    let client = client()?;
    let options = options()?;
    ensure!(
        client
            .with_session(read)?
            .validate()?
            .is_first_application()
    );
    let report = postgres_apply::apply(&client, &options)?;
    ensure!(report.executed && report.created_tables > 0 && report.rebuilt_tables == 0);
    let mut selected = Vec::new();
    client.with_session(|c|query_on(c,"SELECT r.typname::text,a.typname::text,p.relname::text,(SELECT attname::text FROM pg_attribute WHERE attrelid=p.oid AND attnum>0 AND NOT attisdropped ORDER BY attnum LIMIT 1) FROM pg_index i JOIN pg_class k ON k.oid=i.indexrelid JOIN pg_class p ON p.oid=i.indrelid JOIN pg_namespace n ON n.oid=p.relnamespace JOIN pg_type r ON r.oid=k.reltype JOIN pg_type a ON a.oid=r.typarray WHERE n.nspname='public' AND p.relname LIKE '_reference%' ORDER BY p.relname,k.relname LIMIT 1",&[],&mut |mut row|{selected.push((row.take_text(0)?,row.take_text(1)?,row.take_text(2)?,row.take_text(3)?));Ok(())}))?;
    ensure!(
        selected.len() == 1,
        "fixture needs a first-created catalog UNIQUE index type"
    );
    let (row, array, table, column) = selected.remove(0);
    let quote = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
    let case = std::env::var("IBCMD_RS_PG_INDEX_TYPE_CASE")?;
    sql(
        &client,
        &match case.as_str() {
            "row-comment" => format!(
                "COMMENT ON TYPE public.{} IS 'first row annotation'",
                quote(&row)
            ),
            "array-comment" => format!(
                "COMMENT ON TYPE public.{} IS 'first array annotation'",
                quote(&array)
            ),
            "displaced-array" => format!(
                "CREATE TYPE public.{} AS(collision integer); DROP TYPE public.{}",
                quote(&array),
                quote(&array)
            ),
            "index-comment" => format!(
                "COMMENT ON INDEX public.{} IS 'first index annotation'",
                quote(&row)
            ),
            "extension-dependency" => format!(
                "ALTER INDEX public.{} DEPENDS ON EXTENSION plpgsql",
                quote(&row)
            ),
            "table-comment" => format!(
                "COMMENT ON TABLE public.{} IS 'first table annotation'",
                quote(&table)
            ),
            "column-comment" => format!(
                "COMMENT ON COLUMN public.{}.{} IS 'first column annotation'",
                quote(&table),
                quote(&column)
            ),
            "replica-full" => format!("ALTER TABLE public.{} REPLICA IDENTITY FULL", quote(&table)),
            _ => anyhow::bail!("unknown first index type fixture case"),
        },
    )?;
    let before = facts(&client)?;
    let snapshot = client.with_session(|c| read(c)?.fingerprint())?;
    let definitions = catalogs(&client)?;
    let dependencies = index_extension_dependencies(&client)?;
    if case == "extension-dependency" {
        ensure!(
            !dependencies.is_empty(),
            "fixture index dependency was not established"
        );
    }
    let result = postgres_apply::recover(&client, report.recovery_dir.as_ref().unwrap());
    ensure!(
        result.is_err(),
        "first recovery discarded index type postimage change"
    );
    ensure!(format!("{:#}", result.unwrap_err()).contains("changed preserved table"));
    ensure!(
        facts(&client)? == before && client.with_session(|c| read(c)?.fingerprint())? == snapshot
    );
    ensure!(
        catalogs(&client)? == definitions,
        "first recovery changed persistent catalog state after refusal"
    );
    ensure!(index_extension_dependencies(&client)? == dependencies);
    Ok(())
}
