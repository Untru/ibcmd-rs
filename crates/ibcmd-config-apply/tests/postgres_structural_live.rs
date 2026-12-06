//! Opt-in evidence on an owned applied source with a complete synthetic S1 stage.
use anyhow::{Result, ensure};
use ibcmd_config_apply::{
    postgres_apply::{self, Options},
    snapshot::postgres::read,
};
use ibcmd_restructure::{
    postgres::{Renderer, Value},
    schema::{DbSchema, PhysicalTable, SqlType, physical_tables},
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::{
    SqlParam,
    postgres::{PgClient, PgTarget, query_on},
};
#[path = "support/pg_recovery_fault.rs"]
mod recovery_fault;
fn query(client: &PgClient, sql: &str) -> Result<()> {
    client.with_session(|c| c.query(sql, &mut |_| Ok(())))
}
fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('\"', "\"\""))
}
fn tables(bytes: &[u8]) -> Result<Vec<PhysicalTable>> {
    let schema = DbSchema::parse(bytes)?;
    let mut out = Vec::new();
    for n in 0..schema.len() {
        out.extend(physical_tables(&schema.view(n)?)?);
    }
    Ok(out)
}
fn physical(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c|{let mut out=Vec::new();query_on(c,"SELECT json_build_object('table',c.relname,'owner',c.relowner,'options',c.reloptions,'acl',c.relacl,'rowtype_comment',obj_description(c.reltype,'pg_type'),'columns',(SELECT json_agg(json_build_object('name',a.attname,'type',format_type(a.atttypid,a.atttypmod),'notnull',a.attnotnull,'default',pg_get_expr(d.adbin,d.adrelid),'storage',a.attstorage,'comment',col_description(c.oid,a.attnum)) ORDER BY a.attnum) FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped),'indexes',(SELECT json_agg(pg_get_indexdef(i.indexrelid) ORDER BY ic.relname) FROM pg_index i JOIN pg_class ic ON ic.oid=i.indexrelid WHERE i.indrelid=c.oid),'constraints',(SELECT json_agg(json_build_object('name',k.conname,'comment',obj_description(k.oid,'pg_constraint'),'definition',pg_get_constraintdef(k.oid)) ORDER BY k.conname) FROM pg_constraint k WHERE k.conrelid=c.oid))::text FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind='r' ORDER BY c.relname",&[],&mut |mut row|{out.push(row.take_text(0)?);Ok(())})?;Ok(out)})
}
/// A physical sentinel proves all records are protected; it makes no claim
/// about logical 1C object validity or populated Date/RV migration policy.
fn insert_guard(client: &PgClient, table: &PhysicalTable) -> Result<()> {
    let renderer = Renderer::new(63)?;
    let mut values = Vec::new();
    for column in &table.columns {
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
                SqlType::Numeric(_, _) | SqlType::Int | SqlType::BigInt | SqlType::Timestamp => {
                    Value::Integer(0)
                }
                SqlType::NChar(_) | SqlType::NVarChar(_) | SqlType::NVarCharMax => Value::Text(""),
                SqlType::DateTime2 => {
                    anyhow::bail!("Date sentinel is outside this empty-table fixture")
                }
            }
        };
        values.push(renderer.value(column, value)?);
    }
    query(
        client,
        &format!(
            "INSERT INTO public.{} ({}) VALUES ({})",
            quote(&table.name.to_ascii_lowercase()),
            table
                .columns
                .iter()
                .map(|c| quote(&c.name.to_ascii_lowercase()))
                .collect::<Vec<_>>()
                .join(","),
            values.join(",")
        ),
    )
}
fn controls(client: &PgClient) -> Result<Vec<i64>> {
    client.with_session(|c| {
        let mut out = Vec::new();
        for name in ["_ibcmd_empty_control", "_REFERENCE53"] {
            query_on(
                c,
                &format!("SELECT id FROM public.{}", quote(name)),
                &[],
                &mut |r| {
                    out.push(r.i64(0)?);
                    Ok(())
                },
            )?;
        }
        Ok(out)
    })
}
#[test]
#[ignore = "requires an explicitly selected disposable empty-table S1 PostgreSQL stage"]
fn empty_structural_stage_publishes_and_recovers_exactly() -> Result<()> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target.clone());
    query(
        &client,
        "CREATE TABLE IF NOT EXISTS public._ibcmd_empty_control(id integer NOT NULL); INSERT INTO public._ibcmd_empty_control SELECT 1 WHERE NOT EXISTS(SELECT 1 FROM public._ibcmd_empty_control); CREATE TABLE IF NOT EXISTS public.\"_REFERENCE53\"(id integer NOT NULL); INSERT INTO public.\"_REFERENCE53\" SELECT 17 WHERE NOT EXISTS(SELECT 1 FROM public.\"_REFERENCE53\")",
    )?;
    ensure!(controls(&client)? == [1, 17]);
    let source = client.with_session(read)?;
    ensure!(!source.validate()?.is_first_application() && !source.staged.is_empty());
    let before = source.fingerprint()?;
    let table = tables(&source.published_schema)?
        .into_iter()
        .find(|t| t.name.eq_ignore_ascii_case("_reference53"))
        .unwrap();
    let relation = format!("public.{}", quote(&table.name.to_ascii_lowercase()));
    // Both PLAIN and EXTENDED occur on retained native reference columns.
    // This owned variant proves the old storage setting survives recovery.
    query(
        &client,
        &format!("ALTER TABLE {relation} ALTER COLUMN \"_idrref\" SET STORAGE PLAIN"),
    )?;
    let before_physical = physical(&client)?;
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
        rehearse: false,
    };
    insert_guard(&client, &table)?;
    let refused = postgres_apply::apply(&client, &options);
    query(&client, &format!("DELETE FROM {relation}"))?;
    ensure!(refused.err().is_some_and(|e|format!("{e:#}").contains("populated PostgreSQL structural migration")));
    ensure!(client.with_session(read)?.fingerprint()? == before);
    query(
        &client,
        &format!("COMMENT ON COLUMN {relation}.\"_code\" IS 'owned negative witness'"),
    )?;
    let with_comment = physical(&client)?;
    let refused = postgres_apply::apply(&client, &options);
    ensure!(physical(&client)? == with_comment);
    query(
        &client,
        &format!("COMMENT ON COLUMN {relation}.\"_code\" IS NULL"),
    )?;
    ensure!(refused.err().is_some_and(|e| {
        format!("{e:#}").contains("unrepresented PostgreSQL physical properties")
    }));
    let primary = client.with_session(|c| {
        let mut names = Vec::new();
        query_on(c, "SELECT conname::text FROM pg_constraint WHERE conrelid=to_regclass($1) AND contype='p'", &[SqlParam::Text(&relation)], &mut |mut row| { names.push(row.take_text(0)?); Ok(()) })?;
        ensure!(names.len() == 1);
        Ok(names.remove(0))
    })?;
    let array_type = client.with_session(|c| {
        let mut names = Vec::new();
        query_on(c, "SELECT t.typname::text FROM pg_type t JOIN pg_type r ON r.typarray=t.oid JOIN pg_class c ON c.reltype=r.oid WHERE c.oid=to_regclass($1)", &[SqlParam::Text(&relation)], &mut |mut row| { names.push(row.take_text(0)?); Ok(()) })?;
        ensure!(names.len() == 1);
        Ok(names.remove(0))
    })?;
    for target in [
        format!("TYPE {relation}"),
        format!("TYPE public.{}", quote(&array_type)),
        format!("CONSTRAINT {} ON {relation}", quote(&primary)),
    ] {
        query(
            &client,
            &format!("COMMENT ON {target} IS 'owned automatic dependency extra'"),
        )?;
        let annotated = physical(&client)?;
        let refused = postgres_apply::apply(&client, &options);
        ensure!(
            refused.is_err(),
            "automatically dropped annotation was admitted: {target}"
        );
        ensure!(
            client.with_session(read)?.fingerprint()? == before && physical(&client)? == annotated
        );
        query(&client, &format!("COMMENT ON {target} IS NULL"))?;
    }
    query(
        &client,
        &format!("ALTER TABLE {relation} SET (fillfactor=70)"),
    )?;
    let with_options = physical(&client)?;
    let refused = postgres_apply::apply(&client, &options);
    ensure!(physical(&client)? == with_options);
    query(
        &client,
        &format!("ALTER TABLE {relation} RESET (fillfactor)"),
    )?;
    ensure!(refused.err().is_some_and(|e| {
        format!("{e:#}").contains("unrepresented PostgreSQL physical properties")
    }));
    let index = table.indexes.iter().find(|index| !index.clustered).unwrap();
    let index_name = format!("public.{}", quote(&index.name.to_ascii_lowercase()));
    let index_sql = |descending: bool| {
        format!(
            "CREATE {}INDEX {} ON {relation} USING btree ({})",
            if index.unique { "UNIQUE " } else { "" },
            quote(&index.name.to_ascii_lowercase()),
            index
                .columns
                .iter()
                .enumerate()
                .map(|(n, c)| format!(
                    "{}{}",
                    quote(&c.to_ascii_lowercase()),
                    if descending && n == 0 { " DESC" } else { "" }
                ))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    query(&client, &format!("DROP INDEX {index_name}"))?;
    query(&client, &index_sql(true))?;
    let descending = physical(&client)?;
    let refused = postgres_apply::apply(&client, &options);
    ensure!(physical(&client)? == descending);
    query(&client, &format!("DROP INDEX {index_name}"))?;
    query(&client, &index_sql(false))?;
    ensure!(refused.err().is_some_and(|e| {
        format!("{e:#}").contains("unrepresented PostgreSQL physical properties")
    }));
    ensure!(physical(&client)? == before_physical);
    query(
        &client,
        &format!("CREATE RULE ibcmd_empty_rule AS ON DELETE TO {relation} DO INSTEAD NOTHING"),
    )?;
    let refused = postgres_apply::apply(&client, &options);
    query(
        &client,
        &format!("DROP RULE ibcmd_empty_rule ON {relation}"),
    )?;
    ensure!(
        refused.as_ref().err().is_some_and(|e| {
            format!("{e:#}").contains("new PostgreSQL table has unplanned structure")
        }),
        "rule refusal: {refused:?}"
    );
    ensure!(
        client.with_session(read)?.fingerprint()? == before
            && physical(&client)? == before_physical
    );
    query(
        &client,
        "ALTER TABLE public.params ADD CONSTRAINT ibcmd_empty_failure CHECK(attributes=12345) NOT VALID",
    )?;
    let failed = postgres_apply::apply(&client, &options);
    query(
        &client,
        "ALTER TABLE public.params DROP CONSTRAINT ibcmd_empty_failure",
    )?;
    ensure!(
        failed
            .err()
            .is_some_and(|e| format!("{e:#}").contains("ibcmd_empty_failure"))
    );
    ensure!(
        client.with_session(read)?.fingerprint()? == before
            && physical(&client)? == before_physical
            && controls(&client)? == [1, 17]
    );
    options.rehearse = true;
    let rehearsal = postgres_apply::apply(&client, &options)?;
    ensure!(!rehearsal.executed && rehearsal.rehearsal);
    ensure!(postgres_apply::recover(&client, rehearsal.recovery_dir.as_ref().unwrap()).is_err());
    ensure!(
        client.with_session(read)?.fingerprint()? == before
            && physical(&client)? == before_physical
    );
    options.rehearse = false;
    let report = postgres_apply::apply(&client, &options)?;
    ensure!(report.executed && report.rebuilt_tables > 0);
    let output = client.with_session(read)?;
    ensure!(output.staged.is_empty() && output.published_schema != source.published_schema);
    let after = output.fingerprint()?;
    let after_physical = physical(&client)?;
    ensure!(postgres_apply::apply(&client, &options)?.nothing_to_apply);
    let artifact = report.recovery_dir.as_ref().unwrap();
    let new_table = tables(&output.published_schema)?
        .into_iter()
        .find(|t| t.name.eq_ignore_ascii_case(&table.name))
        .unwrap();
    insert_guard(&client, &new_table)?;
    ensure!(postgres_apply::recover(&client, artifact).is_err());
    query(&client, &format!("DELETE FROM {relation}"))?;
    query(&client, "UPDATE public._ibcmd_empty_control SET id=2")?;
    ensure!(postgres_apply::recover(&client, artifact).is_err());
    query(&client, "UPDATE public._ibcmd_empty_control SET id=1")?;
    query(
        &client,
        &format!("COMMENT ON COLUMN {relation}.\"_code\" IS 'changed postimage'"),
    )?;
    ensure!(postgres_apply::recover(&client, artifact).is_err());
    query(
        &client,
        &format!("COMMENT ON COLUMN {relation}.\"_code\" IS NULL"),
    )?;
    query(
        &client,
        &format!("COMMENT ON TYPE {relation} IS 'changed postimage type'"),
    )?;
    ensure!(postgres_apply::recover(&client, artifact).is_err());
    query(&client, &format!("COMMENT ON TYPE {relation} IS NULL"))?;
    recovery_fault::interrupted_recovery(&target, artifact)?;
    ensure!(
        client.with_session(read)?.fingerprint()? == after
            && physical(&client)? == after_physical
            && controls(&client)? == [1, 17]
    );
    postgres_apply::recover(&client, artifact)?;
    ensure!(
        client.with_session(read)?.fingerprint()? == before
            && physical(&client)? == before_physical
            && controls(&client)? == [1, 17]
    );
    eprintln!(
        "empty structural: occupied-source, comment/options/descending-index extras, late SQL failure, rehearsal, apply/repeat, data/catalog drift, actual mid-recovery disconnect and exact physical/config/storage restoration passed; {}",
        artifact.display()
    );
    Ok(())
}

fn identity_environment() -> Result<(PgClient, Options)> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let profile = if std::env::var("IBCMD_RS_PG_TEST_PROFILE")? == "83" {
        BootstrapProfile::Platform83
    } else {
        BootstrapProfile::Platform85
    };
    let client = PgClient::new(target);
    query(
        &client,
        "CREATE TABLE public._ibcmd_empty_control(id integer NOT NULL); INSERT INTO public._ibcmd_empty_control VALUES(1); CREATE TABLE public.\"_REFERENCE53\"(id integer NOT NULL); INSERT INTO public.\"_REFERENCE53\" VALUES(17)",
    )?;
    ensure!(controls(&client)? == [1, 17]);
    ensure!(!client.with_session(read)?.staged.is_empty());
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

fn type_identities(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c| {
        let mut identities = Vec::new();
        query_on(c, "SELECT json_build_object('row',t.oid=c.reltype,'name',t.typname,'namespace',t.typnamespace,'schema',n.nspname)::text FROM pg_class c JOIN pg_type r ON r.oid=c.reltype JOIN pg_type t ON t.oid=r.oid OR t.oid=r.typarray JOIN pg_namespace n ON n.oid=t.typnamespace WHERE c.oid='public._reference53'::regclass ORDER BY (t.oid=c.reltype)", &[], &mut |mut row| { identities.push(row.take_text(0)?); Ok(()) })?;
        ensure!(identities.len() == 2);
        Ok(identities)
    })
}

fn displace_array(client: &PgClient) -> Result<()> {
    query(
        client,
        "CREATE TYPE public.__reference53 AS (collision integer); DROP TYPE public.__reference53",
    )
}

// PostgreSQL renames the row and automatic array types with the table. This
// fixture cleanup uses supported table DDL, never ALTER of the implicit array.
fn reset_type_identity(client: &PgClient) -> Result<()> {
    let temporary = format!("_ibcmd_identity_{}", uuid::Uuid::new_v4().simple());
    query(
        client,
        &format!(
            "ALTER TABLE public._reference53 RENAME TO {}; ALTER TABLE public.{} RENAME TO _reference53",
            quote(&temporary),
            quote(&temporary)
        ),
    )
}

#[test]
#[ignore = "requires a fresh explicitly selected owned PostgreSQL staged clone"]
fn displaced_source_array_identity_refuses_before_replacement() -> Result<()> {
    let (client, options) = identity_environment()?;
    let original = type_identities(&client)?;
    displace_array(&client)?;
    let displaced = type_identities(&client)?;
    ensure!(displaced != original);
    let before = client.with_session(read)?.fingerprint()?;
    let definitions = physical(&client)?;
    let refused = postgres_apply::apply(&client, &options);
    eprintln!(
        "source displaced={displaced:?}; result={refused:?}; actual={:?}",
        type_identities(&client)?
    );
    ensure!(
        refused.is_err(),
        "noncanonical source array identity was admitted"
    );
    ensure!(type_identities(&client)? == displaced);
    ensure!(client.with_session(read)?.fingerprint()? == before);
    ensure!(physical(&client)? == definitions && controls(&client)? == [1, 17]);
    reset_type_identity(&client)?;
    ensure!(type_identities(&client)? == original);
    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed && applied.rebuilt_tables > 0);
    postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap())?;
    ensure!(type_identities(&client)? == original);
    ensure!(client.with_session(read)?.fingerprint()? == before);
    ensure!(physical(&client)? == definitions && controls(&client)? == [1, 17]);
    eprintln!(
        "source type identity refused unchanged; canonical apply/recovery restored names and namespaces exactly"
    );
    Ok(())
}

#[test]
#[ignore = "requires a fresh explicitly selected owned PostgreSQL staged clone"]
fn displaced_postimage_array_identity_prevents_recovery() -> Result<()> {
    let (client, options) = identity_environment()?;
    let source = client.with_session(read)?.fingerprint()?;
    let original = type_identities(&client)?;
    let definitions = physical(&client)?;
    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed && applied.rebuilt_tables > 0);
    let post = client.with_session(read)?.fingerprint()?;
    let post_definitions = physical(&client)?;
    let canonical = type_identities(&client)?;
    displace_array(&client)?;
    let displaced = type_identities(&client)?;
    ensure!(displaced != canonical);
    let refused = postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap());
    eprintln!(
        "postimage displaced={displaced:?}; result={refused:?}; actual={:?}",
        type_identities(&client)?
    );
    ensure!(
        refused.is_err(),
        "recovery discarded persistent array type identity drift"
    );
    ensure!(type_identities(&client)? == displaced);
    ensure!(client.with_session(read)?.fingerprint()? == post);
    ensure!(physical(&client)? == post_definitions && controls(&client)? == [1, 17]);
    reset_type_identity(&client)?;
    ensure!(type_identities(&client)? == canonical);
    postgres_apply::recover(&client, applied.recovery_dir.as_ref().unwrap())?;
    ensure!(type_identities(&client)? == original);
    ensure!(client.with_session(read)?.fingerprint()? == source);
    ensure!(physical(&client)? == definitions && controls(&client)? == [1, 17]);
    eprintln!(
        "postimage identity drift refused unchanged; coherent recovery restored source and all type identities"
    );
    Ok(())
}
