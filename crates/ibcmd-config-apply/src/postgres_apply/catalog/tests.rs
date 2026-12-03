//! Opt-in tests use only an explicitly selected disposable SQL clone.
use super::*;
use crate::postgres_apply::{self, Attempt, Options, attempt};
use crate::snapshot::postgres::read;
use crate::sql::postgres::{PgClient, PgTarget};
use ibcmd_restructure::schema::{DbSchema, physical_tables};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};

#[test]
fn physical_publication_locks_the_global_ddl_hook_catalog() {
    assert!(PERSISTENT.contains(&"pg_event_trigger"));
    assert!(super::super::populated::catalog_lockset().contains(&"pg_event_trigger"));
}

fn environment() -> Result<(PgClient, Options)> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let profile = match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
        "83" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("expected explicitly selected 83 or 85 profile"),
    };
    Ok((
        PgClient::new(target),
        Options {
            bootstrap: BootstrapOptions {
                profile,
                ..Default::default()
            },
            recovery_root: std::path::PathBuf::from(
                std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
                    .context("recovery parent not selected")?,
            )
            .join(uuid::Uuid::new_v4().to_string()),
            rehearse: false,
        },
    ))
}

fn execute(c: &mut PgConnection, sql: &str) -> Result<()> {
    c.query(sql, &mut |_| Ok(()))
}

fn facts(c: &mut PgConnection) -> Result<Vec<String>> {
    let sql = PERSISTENT
        .iter()
        .map(|catalog| {
            // VACUUM/ANALYZE estimates and freeze horizons are maintenance
            // state; retain all persistent identity, ACL and definition fields.
            let value=if *catalog=="pg_class" {
                "(to_jsonb(t)-ARRAY['relpages','reltuples','relallvisible','relallfrozen','relfrozenxid','relminmxid'])::text"
            } else { "row_to_json(t)::text" };
            format!(
                "SELECT '{catalog}:'||{value} AS fact FROM pg_catalog.\"{catalog}\" t"
            )
        })
        .collect::<Vec<_>>()
        .join(" UNION ALL ")
        + " ORDER BY fact";
    let mut values = Vec::new();
    query_on(c, &sql, &[], &mut |mut row| {
        values.push(row.take_text(0)?);
        Ok(())
    })?;
    Ok(values)
}

fn require_facts(c: &mut PgConnection, before: &[String]) -> Result<()> {
    let after = facts(c)?;
    let before = before.iter().collect::<BTreeSet<_>>();
    let after = after.iter().collect::<BTreeSet<_>>();
    ensure!(
        after == before,
        "persistent catalog differences: removed={:?}; added={:?}",
        before.difference(&after).take(5).collect::<Vec<_>>(),
        after.difference(&before).take(5).collect::<Vec<_>>()
    );
    Ok(())
}

fn source(c: &mut PgConnection) -> Result<Vec<u8>> {
    let inventory = physical::relations(c)?;
    Ok(serde_json::to_vec(&(
        read(c)?.fingerprint()?,
        physical::core_definitions(c)?,
        physical::preserved(c, &inventory)?,
    ))?)
}

#[test]
#[ignore = "requires an explicitly selected disposable PostgreSQL clone"]
fn persistent_catalog_writers_are_blocked_before_snapshot() -> Result<()> {
    let (client, _) = environment()?;
    let primary = client.with_session(|c| {
        let mut names=Vec::new();
        query_on(c, "SELECT conname::text FROM pg_constraint WHERE conrelid='public._reference53'::regclass AND contype='p'", &[], &mut |mut r| {names.push(r.take_text(0)?); Ok(())})?;
        ensure!(names.len()==1);
        Ok(names.remove(0))
    })?;
    client.with_session(|c| execute(c, "CREATE SCHEMA ibcmd_catalog_namespace; CREATE TYPE public.ibcmd_catalog_composite AS (id integer); CREATE PUBLICATION ibcmd_catalog_publication"))?;
    let cases = [
        ("array displacement", "CREATE TYPE public.__reference53 AS (collision integer); DROP TYPE public.__reference53".to_owned()),
        ("row-type comment", "COMMENT ON TYPE public._reference53 IS 'owned concurrent row type annotation'".to_owned()),
        ("array-type comment", "COMMENT ON TYPE public.__reference53 IS 'owned concurrent array annotation'".to_owned()),
        ("constraint comment", format!("COMMENT ON CONSTRAINT \"{}\" ON public._reference53 IS 'owned concurrent constraint annotation'",primary.replace('"',"\"\""))),
        ("index rename", format!("ALTER INDEX public.\"{}\" RENAME TO ibcmd_catalog_renamed_index",primary.replace('"',"\"\""))),
        ("namespace rename", "ALTER SCHEMA ibcmd_catalog_namespace RENAME TO ibcmd_catalog_renamed_namespace".to_owned()),
        ("type namespace", "ALTER TYPE public.ibcmd_catalog_composite SET SCHEMA ibcmd_catalog_namespace".to_owned()),
        ("type ACL", "REVOKE ALL ON TYPE public._reference53 FROM CURRENT_USER".to_owned()),
        ("table ACL", "REVOKE SELECT ON TABLE public._reference53 FROM CURRENT_USER".to_owned()),
        ("column statistics definition", "ALTER TABLE public._reference53 ALTER COLUMN _code SET STATISTICS 17".to_owned()),
        ("check constraint", "ALTER TABLE public._reference53 ADD CONSTRAINT ibcmd_catalog_check CHECK (_code IS NOT NULL)".to_owned()),
        ("extended statistics definition", "CREATE STATISTICS public.ibcmd_catalog_statistics ON _code,_description FROM public._reference53".to_owned()),
        ("row security policy", "CREATE POLICY ibcmd_catalog_policy ON public._reference53 USING (true)".to_owned()),
        ("publication membership", "ALTER PUBLICATION ibcmd_catalog_publication ADD TABLE public._reference53".to_owned()),
    ];
    // Prove these are supported DDL operations and actually change persistent
    // facts, then roll back each control before testing concurrent rejection.
    for (name, sql) in &cases {
        client.with_session(|c| {
            let before = facts(c)?;
            execute(c, "BEGIN")?;
            let result = (|| {
                execute(c, sql)?;
                ensure!(facts(c)? != before, "DDL control changed no fact: {name}");
                Ok(())
            })();
            execute(c, "ROLLBACK")?;
            result?;
            ensure!(
                facts(c)? == before,
                "control rollback changed catalog: {name}"
            );
            Ok(())
        })?;
    }
    let before = client.with_session(source)?;
    let before_facts = client.with_session(facts)?;
    client.with_session(|c| {
        let inventory = physical::relations(c)?;
        let names = inventory.iter().map(String::as_str).collect::<Vec<_>>();
        // RED checkpoint used begin_with_full_inventory here: type collision
        // committed successfully despite the complete application table lock.
        let mut transaction = LockedSnapshot::begin_with_catalog_lockset(c, &names, PERSISTENT)?;
        for (name, sql) in &cases {
            let outcome = client_with_independent_connection(&client, |other| {
                execute(other, "SET lock_timeout='150ms'; BEGIN")?;
                let result = execute(other, sql);
                execute(other, "ROLLBACK")?;
                Ok(result)
            })?;
            ensure!(
                outcome.is_err(),
                "concurrent {name} succeeded while apply holds protected catalogs"
            );
            let message = format!("{:#}", outcome.unwrap_err());
            ensure!(
                message.contains("55P03"),
                "unexpected concurrent {name} result: {message}"
            );
            eprintln!("catalog writer {name}: blocked with 55P03; rollback exact");
        }
        ensure!(facts(transaction.connection())? == before_facts);
        drop(transaction);
        Ok(())
    })?;
    ensure!(client.with_session(source)? == before);
    ensure!(client.with_session(facts)? == before_facts);
    client.with_session(|c| {
        execute(c, "BEGIN")?;
        let label = execute(
            c,
            "SECURITY LABEL ON TYPE public._reference53 IS 'owned-label-capability-probe'",
        );
        execute(c, "ROLLBACK")?;
        if let Err(error) = label {
            let error = format!("{error:#}");
            ensure!(
                error.contains("no security label providers"),
                "unexpected label capability result: {error}"
            );
            eprintln!("actual SECURITY LABEL provider scenario unavailable: {error}");
        } else {
            anyhow::bail!("provider present: add its real concurrent label mutation to the matrix");
        }
        let inventory = physical::relations(c)?;
        let names = inventory.iter().map(String::as_str).collect::<Vec<_>>();
        let _tx = LockedSnapshot::begin_with_catalog_lockset(c, &names, PERSISTENT)?;
        let error = client_with_independent_connection(&client, |other| {
            execute(other, "BEGIN")?;
            let result = execute(
                other,
                "LOCK TABLE pg_catalog.pg_seclabel IN ROW EXCLUSIVE MODE NOWAIT",
            );
            execute(other, "ROLLBACK")?;
            Ok(result)
        })?
        .unwrap_err();
        ensure!(format!("{error:#}").contains("55P03"));
        eprintln!(
            "pg_seclabel writer-intent lock blocked; this does not claim provider mutation coverage"
        );
        Ok(())
    })?;
    client.with_session(|c| execute(c,"DROP PUBLICATION ibcmd_catalog_publication; DROP TYPE public.ibcmd_catalog_composite; DROP SCHEMA ibcmd_catalog_namespace"))?;
    Ok(())
}

// PgClient serializes its own sessions; an independently constructed client
// uses the same selected disposable target without sharing its Mutex.
fn client_with_independent_connection<T>(
    _: &PgClient,
    run: impl FnOnce(&mut PgConnection) -> Result<T>,
) -> Result<T> {
    let (other, _) = environment()?;
    other.with_session(run)
}

#[test]
#[ignore = "requires an explicitly selected disposable PostgreSQL S1 stage"]
fn read_only_preview_refuses_changed_source_before_artifacts() -> Result<()> {
    let (client, options) = environment()?;
    let before = client.with_session(source)?;
    let original_facts = client.with_session(facts)?;
    let toggle = "UPDATE public.configsave SET attributes=attributes # 2 WHERE (filename,partno)=(SELECT filename,partno FROM public.configsave ORDER BY filename,partno LIMIT 1)";
    let cases = [
        ("staged header", toggle, toggle),
        (
            "row-type annotation",
            "COMMENT ON TYPE public._reference53 IS 'owned preview drift'",
            "COMMENT ON TYPE public._reference53 IS NULL",
        ),
        (
            "array identity",
            "CREATE TYPE public.__reference53 AS (collision integer); DROP TYPE public.__reference53",
            "ALTER TABLE public._reference53 RENAME TO _ibcmd_catalog_temprename; ALTER TABLE public._ibcmd_catalog_temprename RENAME TO _reference53",
        ),
        (
            "relation inventory",
            "CREATE TABLE public.ibcmd_catalog_extra(id integer)",
            "DROP TABLE public.ibcmd_catalog_extra",
        ),
    ];
    for (name, change, restore) in cases {
        let preview = client.with_session(|c| {
            match attempt(c, &options, None, Default::default(), Default::default())? {
                Attempt::Preview(preview) => Ok(preview),
                Attempt::Complete(_) => {
                    anyhow::bail!("fixture did not produce a catalog-mutating plan")
                }
            }
        })?;
        ensure!(!options.recovery_root.exists() && client.with_session(source)? == before);
        client.with_session(|c| execute(c, change))?;
        let changed = client.with_session(source)?;
        let changed_facts = client.with_session(facts)?;
        ensure!(changed != before || changed_facts != original_facts);
        let refused = client.with_session(|c| {
            attempt(
                c,
                &options,
                Some(preview),
                Default::default(),
                Default::default(),
            )
        });
        ensure!(
            refused.is_err(),
            "fresh protected snapshot admitted stale {name}"
        );
        ensure!(!options.recovery_root.exists() && client.with_session(source)? == changed);
        client.with_session(|c| require_facts(c, &changed_facts))?;
        client.with_session(|c| execute(c, restore))?;
        ensure!(client.with_session(source)? == before);
        client.with_session(|c| require_facts(c, &original_facts))?;
        eprintln!(
            "preview {name}: no artifact/data/DDL write; fresh snapshot refused external change and preserved it exactly"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable PostgreSQL clone"]
fn reservations_refuse_unrelated_automatic_type_displacement() -> Result<()> {
    let (client, _) = environment()?;
    client.with_session(|c| execute(c,"CREATE TYPE public.ibcmd_catalog_future AS (id integer); CREATE TYPE public._ibcmd_catalog_array AS (id integer); CREATE TYPE public.ibcmd_catalog_generationng AS (id integer); CREATE TYPE public._ibcmd_catalog_ngarrayng AS (id integer)"))?;
    let before = client.with_session(source)?;
    let catalog_before = client.with_session(facts)?;
    client.with_session(|c| {
        let inventory = physical::relations(c)?;
        let names = inventory.iter().map(String::as_str).collect::<Vec<_>>();
        let mut tx = LockedSnapshot::begin_with_catalog_lockset(c, &names, PERSISTENT)?;
        let schema = DbSchema::parse(&tx.snapshot().published_schema)?;
        let mut model = Vec::new();
        for index in 0..schema.len() {
            model.extend(physical_tables(&schema.view(index)?)?);
        }
        let mut table = model
            .into_iter()
            .next()
            .context("no physical fixture table")?;
        for (name, generation) in [
            ("_ibcmd_catalog_future", false),
            ("ibcmd_catalog_array", false),
            ("_ibcmd_catalog_generation", true),
            ("ibcmd_catalog_ngarray", true),
        ] {
            table.name = name.to_owned();
            let error = reserve_types(
                tx.connection(),
                std::slice::from_ref(&table),
                &[],
                generation,
            )
            .unwrap_err();
            ensure!(format!("{error:#}").contains("unrelated object"));
        }
        require_facts(tx.connection(), &catalog_before)?;
        Ok(())
    })?;
    ensure!(
        client.with_session(source)? == before && client.with_session(facts)? == catalog_before
    );
    client.with_session(|c| {
        execute(
            c,
            "DROP TYPE public.ibcmd_catalog_future; DROP TYPE public._ibcmd_catalog_array; DROP TYPE public.ibcmd_catalog_generationng; DROP TYPE public._ibcmd_catalog_ngarrayng",
        )
    })?;
    eprintln!(
        "row/array reservations rejected unrelated automatic types before CREATE, preserving exact names/namespaces"
    );
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable PostgreSQL clone"]
fn index_reservations_refuse_all_final_generation_row_array_collisions() -> Result<()> {
    let (client, _) = environment()?;
    client.with_session(|c|execute(c,"CREATE TYPE public._ibcmd_idx_row AS(id integer); CREATE TYPE public.__ibcmd_idx_array AS(id integer); CREATE TYPE public._ibcmd_idx_generationng AS(id integer); CREATE TYPE public.__ibcmd_idx_ngarrayng AS(id integer)"))?;
    let before = client.with_session(source)?;
    let catalog_before = client.with_session(facts)?;
    client.with_session(|c| {
        let inventory = physical::relations(c)?;
        let names = inventory.iter().map(String::as_str).collect::<Vec<_>>();
        let mut tx = LockedSnapshot::begin_with_catalog_lockset(c, &names, PERSISTENT)?;
        let schema = DbSchema::parse(&tx.snapshot().published_schema)?;
        let mut table = (0..schema.len())
            .map(|i| physical_tables(&schema.view(i)?))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .find(|t| t.indexes.iter().any(|i| i.unique))
            .context("fixture needs an explicit unique index")?;
        let mut index = table.indexes.iter().find(|i| i.unique).unwrap().clone();
        table.name = "_ibcmd_idx_plan".into();
        for (name, generation, collision) in [
            ("_ibcmd_idx_row", false, "_ibcmd_idx_row"),
            ("_ibcmd_idx_array", false, "__ibcmd_idx_array"),
            ("_ibcmd_idx_generation", true, "_ibcmd_idx_generationng"),
            ("_ibcmd_idx_ngarray", true, "__ibcmd_idx_ngarrayng"),
        ] {
            index.name = name.into();
            table.indexes = vec![index.clone()];
            let error = reserve_types(
                tx.connection(),
                std::slice::from_ref(&table),
                &[],
                generation,
            )
            .unwrap_err();
            ensure!(
                format!("{error:#}").contains(collision),
                "wrong type reservation refusal: {error:#}"
            );
        }
        require_facts(tx.connection(), &catalog_before)?;
        Ok(())
    })?;
    ensure!(
        client.with_session(source)? == before && client.with_session(facts)? == catalog_before
    );
    client.with_session(|c|execute(c,"DROP TYPE public._ibcmd_idx_row; DROP TYPE public.__ibcmd_idx_array; DROP TYPE public._ibcmd_idx_generationng; DROP TYPE public.__ibcmd_idx_ngarrayng"))?;
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected fresh disposable SQL clone and expected capability"]
fn publication_catalog_privileges_follow_actual_ddl() -> Result<()> {
    let (client, options) = environment()?;
    let expectation = std::env::var("IBCMD_RS_PG_TEST_CATALOG_CAPABILITY")?;
    ensure!(["first-ddl", "structural", "first-no-ddl", "body"].contains(&expectation.as_str()));
    client.with_session(|c| execute(c,"DO $fixture$ DECLARE t record; BEGIN FOR t IN SELECT c.relname FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind='r' LOOP EXECUTE format('ALTER TABLE public.%I OWNER TO pg_read_all_data',t.relname); END LOOP; END $fixture$"))?;
    let before = client.with_session(source)?;
    let before_facts = client.with_session(facts)?;
    let result = client.with_session(|c| {
        execute(c, "SET ROLE pg_read_all_data")?;
        postgres_apply::apply_on(c, &options)
    });
    if ["first-ddl", "structural"].contains(&expectation.as_str()) {
        let message = format!("{:#}", result.unwrap_err());
        ensure!(
            message.contains("native LOCK privileges") && message.contains("42501"),
            "unexpected permission refusal: {message}"
        );
        ensure!(
            !options.recovery_root.exists(),
            "read-only preview wrote an artifact before permission refusal"
        );
        ensure!(
            client.with_session(source)? == before,
            "permission refusal changed source"
        );
        client.with_session(|c| require_facts(c, &before_facts))?;
        eprintln!(
            "{expectation}: explicit catalog privilege refusal before artifact/DDL/service writes; full captured source/catalog unchanged"
        );
    } else {
        let report = result?;
        ensure!(report.executed && report.created_tables == 0 && report.rebuilt_tables == 0);
        let repeated = client.with_session(|c| {
            execute(c, "SET ROLE pg_read_all_data")?;
            postgres_apply::apply_on(c, &options)
        })?;
        ensure!(repeated.nothing_to_apply);
        let artifact = report.recovery_dir.as_ref().unwrap();
        let recovery = postgres_apply::recovery::load(artifact)?;
        client.with_session(|c| {
            execute(c, "SET ROLE pg_read_all_data")?;
            postgres_apply::recover_on(c, artifact, &recovery)
        })?;
        ensure!(client.with_session(source)? == before);
        eprintln!(
            "{expectation}: apply, no-op repeat and non-destructive exact recovery without catalog LOCK privilege passed"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected fresh disposable SQL staged clone"]
fn destructive_recovery_requires_catalog_privileges_before_writes() -> Result<()> {
    let (client, options) = environment()?;
    let report = postgres_apply::apply(&client, &options)?;
    ensure!(report.executed && (report.created_tables > 0 || report.rebuilt_tables > 0));
    let artifact = report.recovery_dir.as_ref().unwrap();
    let recovery = postgres_apply::recovery::load(artifact)?;
    client.with_session(|c| execute(c,"DO $fixture$ DECLARE t record; BEGIN FOR t IN SELECT c.relname FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind='r' LOOP EXECUTE format('ALTER TABLE public.%I OWNER TO pg_read_all_data',t.relname); END LOOP; END $fixture$"))?;
    let before = client.with_session(source)?;
    let catalog_before = client.with_session(facts)?;
    let refused = client.with_session(|c| {
        execute(c, "SET ROLE pg_read_all_data")?;
        postgres_apply::recover_on(c, artifact, &recovery)
    });
    let error = format!("{:#}", refused.unwrap_err());
    ensure!(
        error.contains("native LOCK privileges") && error.contains("42501"),
        "unexpected destructive recovery result: {error}"
    );
    ensure!(
        client.with_session(source)? == before && client.with_session(facts)? == catalog_before
    );
    eprintln!(
        "destructive recovery requires catalog capability before postimage inspection or any DROP/service writes; exact source/catalog preserved"
    );
    Ok(())
}
