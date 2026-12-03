//! Explicit first-apply/repeat/rehearse/recover evidence on an own-created
//! disposable database containing a complete, unapplied synthetic stage.
use anyhow::{Result, ensure};
#[path = "support/first_publication_postimage.rs"]
mod first_publication_postimage;
#[path = "support/pg_recovery_fault.rs"]
mod recovery_fault;
use ibcmd_config_apply::{
    portable,
    postgres_apply::{self, Options},
    snapshot::{StoredTimestamp, postgres::read},
};
use ibcmd_restructure::{
    initial::{InitialTableRows, InitialValue},
    postgres::{Renderer, Value},
    schema::{DbSchema, SqlType, physical_tables},
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::{
    SqlParam,
    postgres::{PgClient, PgTarget, query_on},
};

fn tables(bytes: &[u8]) -> Result<Vec<ibcmd_restructure::schema::PhysicalTable>> {
    let schema = DbSchema::parse(bytes)?;
    let mut tables = Vec::new();
    for position in 0..schema.len() {
        tables.extend(physical_tables(&schema.view(position)?)?);
    }
    Ok(tables)
}

fn initial_postimage(
    client: &PgClient,
    groups: &[InitialTableRows],
) -> Result<Vec<Vec<Vec<InitialValue>>>> {
    let renderer = Renderer::new(63)?;
    client.with_session(|connection| {
        let mut all = Vec::new();
        for group in groups {
            let selection = group
                .columns()
                .iter()
                .map(|column| -> Result<String> {
                    let name = renderer.identifier(&column.name)?;
                    Ok(match column.sql_type {
                        SqlType::Reference => name,
                        SqlType::Numeric(_, 0) => format!("{name}::text"),
                        _ => anyhow::bail!("unexpected test seed column"),
                    })
                })
                .collect::<Result<Vec<_>>>()?
                .join(",");
            let statement = format!(
                "SELECT {selection} FROM public.{}",
                renderer.identifier(group.table())?
            );
            let mut values = Vec::new();
            query_on(connection, &statement, &[], &mut |mut row| {
                let mut cells = Vec::new();
                for (index, column) in group.columns().iter().enumerate() {
                    cells.push(match column.sql_type {
                        SqlType::Reference => InitialValue::Reference(
                            row.take_binary(index)?
                                .try_into()
                                .map_err(|_| anyhow::anyhow!("initial reference width differs"))?,
                        ),
                        SqlType::Numeric(_, 0) => {
                            InitialValue::UnsignedDecimal(row.take_text(index)?.parse()?)
                        }
                        _ => anyhow::bail!("unexpected test seed column"),
                    });
                }
                values.push(cells);
                Ok(())
            })?;
            values.sort_unstable();
            all.push(values);
        }
        Ok(all)
    })
}

#[test]
#[ignore = "requires an explicitly selected disposable own-created PostgreSQL first Enum stage"]
fn seeded_first_apply_rehearsal_drift_exact_recovery() -> Result<()> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target);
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
    let plan = portable::plan_first(
        &source,
        &options.bootstrap,
        &StoredTimestamp::PostgreSql("2026-01-01T00:00:00.000000 AD".into()),
    )?;
    let groups = plan.initial_rows();
    ensure!(
        groups.iter().any(|group| group.rows().is_empty())
            && groups.iter().any(|group| !group.rows().is_empty()),
        "test requires both empty and ordered nonempty Enum groups"
    );
    let expected = groups
        .iter()
        .map(|group| {
            let mut rows = group.rows().to_vec();
            rows.sort_unstable();
            rows
        })
        .collect::<Vec<_>>();
    let rehearsal = postgres_apply::apply(&client, &options)?;
    ensure!(!rehearsal.executed && client.with_session(read)?.fingerprint()? == before);
    ensure!(postgres_apply::recover(&client, rehearsal.recovery_dir.as_ref().unwrap()).is_err());
    options.rehearse = false;
    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed && initial_postimage(&client, groups)? == expected);
    let after = client.with_session(read)?.fingerprint()?;
    let idle = postgres_apply::apply(&client, &options)?;
    ensure!(
        idle.nothing_to_apply
            && initial_postimage(&client, groups)? == expected
            && client.with_session(read)?.fingerprint()? == after
    );
    let artifact = applied.recovery_dir.as_ref().unwrap();
    let manifest_path = artifact.join("manifest.json");
    let manifest_bytes = std::fs::read(&manifest_path)?;
    let mut altered: serde_json::Value = serde_json::from_slice(&manifest_bytes)?;
    ensure!(
        altered["initial_rows"]
            .as_array()
            .is_some_and(|rows| rows.len() == groups.len())
    );
    altered["initial_rows"].as_array_mut().unwrap().pop();
    std::fs::write(&manifest_path, serde_json::to_vec(&altered)?)?;
    let rejected = postgres_apply::recover(&client, artifact);
    std::fs::write(&manifest_path, &manifest_bytes)?;
    ensure!(rejected.is_err() && initial_postimage(&client, groups)? == expected);
    let group = groups
        .iter()
        .find(|group| !group.rows().is_empty())
        .unwrap();
    let [reference, ordinal] = group.rows()[0].as_slice() else {
        anyhow::bail!("unexpected seed test shape")
    };
    let (InitialValue::Reference(reference), InitialValue::UnsignedDecimal(ordinal)) =
        (reference, ordinal)
    else {
        anyhow::bail!("unexpected seed test types")
    };
    let renderer = Renderer::new(63)?;
    let table = format!("public.{}", renderer.identifier(group.table())?);
    let id = renderer.identifier(&group.columns()[0].name)?;
    let order = renderer.identifier(&group.columns()[1].name)?;
    let previous = ordinal.to_string();
    let unused = group.rows().len().to_string();
    let update = format!("UPDATE {table} SET {order}=$2::numeric WHERE {id}=$1");
    let insert = format!("INSERT INTO {table} ({id},{order}) VALUES($1,$2::numeric)");
    let delete = format!("DELETE FROM {table} WHERE {id}=$1");
    let run = |sql: &str, params: &[SqlParam<'_>]| -> Result<()> {
        client.with_session(|connection| {
            query_on(connection, sql, params, &mut |_| Ok(()))?;
            Ok(())
        })
    };
    let assert_refusal = || -> Result<()> {
        let drift = initial_postimage(&client, groups)?;
        ensure!(drift != expected);
        ensure!(
            postgres_apply::recover(&client, artifact).is_err(),
            "recovery accepted changed generated rows"
        );
        ensure!(
            initial_postimage(&client, groups)? == drift
                && client.with_session(read)?.fingerprint()? == after
        );
        Ok(())
    };
    run(
        &update,
        &[SqlParam::Binary(reference), SqlParam::Text(&unused)],
    )?;
    assert_refusal()?;
    run(
        &update,
        &[SqlParam::Binary(reference), SqlParam::Text(&previous)],
    )?;
    run(&delete, &[SqlParam::Binary(reference)])?;
    assert_refusal()?;
    run(
        &insert,
        &[SqlParam::Binary(reference), SqlParam::Text(&previous)],
    )?;
    let extra = [0; 16];
    run(
        &insert,
        &[SqlParam::Binary(&extra), SqlParam::Text(&unused)],
    )?;
    assert_refusal()?;
    run(&delete, &[SqlParam::Binary(&extra)])?;
    ensure!(initial_postimage(&client, groups)? == expected);
    postgres_apply::recover(&client, artifact)?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    eprintln!(
        "seeded PostgreSQL first publication: complete records, rehearsal, repeat, artifact and row drift refusal, exact recovery passed"
    );
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable own-created PostgreSQL first ExchangePlan stage"]
fn exchange_node_first_apply_rehearsal_seed_parameters_drift_and_recovery() -> Result<()> {
    use anyhow::Context;
    let database = std::env::var("IBCMD_RS_PG_TEST_DATABASE")?;
    let suffix = database
        .strip_prefix("ibcmd817_node_")
        .context("owned node lab database required")?;
    ensure!(
        suffix.len() == 8 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "invalid owned node lab database name"
    );
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &database,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target);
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
            .context("explicit recovery directory")?
            .into(),
        rehearse: true,
    };
    let plan = portable::plan_first(
        &source,
        &options.bootstrap,
        &StoredTimestamp::PostgreSql("2026-01-01T00:00:00.000000 AD".into()),
    )?;
    let group = plan
        .initial_rows()
        .iter()
        .find(|group| {
            group
                .columns()
                .iter()
                .any(|column| column.sql_type == SqlType::Timestamp)
        })
        .context("ExchangePlan node seed required")?;
    let table = format!("public.{}", Renderer::new(63)?.identifier(group.table())?);
    let run = |statement: &str| -> Result<()> {
        client.with_session(|connection| {
            query_on(connection, statement, &[], &mut |_| Ok(()))?;
            Ok(())
        })
    };
    let row = || -> Result<String> {
        client.with_session(|connection| {
            let mut values = Vec::new();
            query_on(
                connection,
                &format!("SELECT row_to_json(n)::text FROM {table} n"),
                &[],
                &mut |mut row| {
                    values.push(row.take_text(0)?);
                    Ok(())
                },
            )?;
            ensure!(values.len() == 1, "current node cardinality differs");
            Ok(values.remove(0))
        })
    };
    let rehearsal = postgres_apply::apply(&client, &options)?;
    ensure!(!rehearsal.executed && client.with_session(read)?.fingerprint()? == before);
    ensure!(postgres_apply::recover(&client, rehearsal.recovery_dir.as_ref().unwrap()).is_err());
    options.rehearse = false;
    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed);
    let artifact = applied.recovery_dir.as_ref().unwrap();
    let manifest_path = artifact.join("manifest.json");
    let manifest_bytes = std::fs::read(&manifest_path)?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes)?;
    ensure!(manifest["format"] == "ibcmd-postgres-seeded-first-recovery-v2");
    let actual = row()?;
    let actual_values: serde_json::Value = serde_json::from_str(&actual)?;
    ensure!(
        actual_values["_version"] == 0
            && actual_values["_marked"] == false
            && actual_values["_code"] == ""
            && actual_values["_description"] == ""
            && actual_values["_sentno"] == 0
            && actual_values["_receivedno"] == 0
    );
    let after = client.with_session(read)?.fingerprint()?;
    ensure!(
        postgres_apply::apply(&client, &options)?.nothing_to_apply
            && row()? == actual
            && client.with_session(read)?.fingerprint()? == after
    );
    for field in ["generation", "clock"] {
        let mut altered = manifest.clone();
        let value = altered["node_seed_parameters"][field][0]
            .as_u64()
            .context("seed parameter array")?;
        altered["node_seed_parameters"][field][0] = serde_json::json!(value ^ 1);
        std::fs::write(&manifest_path, serde_json::to_vec(&altered)?)?;
        let refused = postgres_apply::recover(&client, artifact);
        std::fs::write(&manifest_path, &manifest_bytes)?;
        ensure!(
            refused.is_err()
                && row()? == actual
                && client.with_session(read)?.fingerprint()? == after
        );
    }
    for (change, reset) in [
        ("_version=1", "_version=0"),
        ("_code='changed'", "_code=''"),
    ] {
        run(&format!("UPDATE {table} SET {change}"))?;
        let drift = row()?;
        ensure!(drift != actual);
        ensure!(
            postgres_apply::recover(&client, artifact).is_err()
                && row()? == drift
                && client.with_session(read)?.fingerprint()? == after
        );
        run(&format!("UPDATE {table} SET {reset}"))?;
        ensure!(row()? == actual);
    }
    postgres_apply::recover(&client, artifact)?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    eprintln!(
        "PostgreSQL Node seed, rehearsal, repeat, parameter/row drift refusal, exact recovery passed"
    );
    Ok(())
}

#[test]
#[ignore = "requires explicitly prepared disposable ScheduledJob first publication database"]
fn scheduled_job_first_apply_repeat_and_exact_recovery() -> Result<()> {
    use anyhow::Context;
    let database = std::env::var("IBCMD_RS_PG_TEST_DATABASE")?;
    let suffix = database
        .strip_prefix("ibcmd817_job_")
        .context("owned scheduled job lab database required")?;
    ensure!(suffix.len() == 8 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let client = PgClient::new(PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &database,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?);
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
            .context("explicit recovery directory")?
            .into(),
        rehearse: true,
    };
    let staged = portable::plan_first(
        &source,
        &options.bootstrap,
        &StoredTimestamp::PostgreSql("2026-01-01T00:00:00.000000 AD".into()),
    )?;
    let group = staged
        .initial_rows()
        .iter()
        .find(|g| {
            g.rows()
                .iter()
                .flatten()
                .any(|v| matches!(v, InitialValue::GeneratedBinary16(_)))
        })
        .context("predefined scheduled job seed required")?;
    let [
        _,
        InitialValue::Text(description),
        InitialValue::Text(key),
        ..,
    ] = group.rows()[0].as_slice()
    else {
        anyhow::bail!("invalid scheduled-job seed text shape");
    };
    let description_cast = Renderer::new(63)?.column_type(&group.columns()[1])?;
    let table = format!("public.{}", Renderer::new(63)?.identifier(group.table())?);
    let run = |statement: &str| -> Result<()> {
        client.with_session(|c| {
            query_on(c, statement, &[], &mut |_| Ok(()))?;
            Ok(())
        })
    };
    let row = || -> Result<String> {
        client.with_session(|c| {
            let mut result = Vec::new();
            query_on(
                c,
                &format!("SELECT row_to_json(j)::text FROM {table} j"),
                &[],
                &mut |mut r| {
                    result.push(r.take_text(0)?);
                    Ok(())
                },
            )?;
            ensure!(result.len() == 1);
            Ok(result.remove(0))
        })
    };
    let rehearsal = postgres_apply::apply(&client, &options)?;
    ensure!(!rehearsal.executed && client.with_session(read)?.fingerprint()? == before);
    options.rehearse = false;
    let applied = postgres_apply::apply(&client, &options)?;
    ensure!(applied.executed);
    let artifact = applied
        .recovery_dir
        .as_ref()
        .context("sealed job recovery artifact")?;
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(artifact.join("manifest.json"))?)?;
    ensure!(manifest["format"] == "ibcmd-postgres-seeded-first-recovery-v2");
    let initial = row()?;
    let actual: serde_json::Value = serde_json::from_str(&initial)?;
    ensure!(
        actual["_description"] == description.as_str()
            && actual["_jobkey"] == key.as_str()
            && actual["_use"] == false
            && actual["_restartcount"] == 7
            && actual["_restartperiod"] == 25
            && actual["_parameters"] == "\\x4120"
    );
    let after = client.with_session(read)?.fingerprint()?;
    ensure!(postgres_apply::apply(&client, &options)?.nothing_to_apply && row()? == initial);
    for (change, is_description) in [
        ("_description=_description || ' '", true),
        ("_parameters=_parameters || decode('00','hex')", false),
    ] {
        run(&format!("UPDATE {table} SET {change}"))?;
        let drift = row()?;
        ensure!(
            drift != initial
                && postgres_apply::recover(&client, artifact).is_err()
                && row()? == drift
                && client.with_session(read)?.fingerprint()? == after
        );
        if is_description {
            client.with_session(|connection| {
                query_on(
                    connection,
                    &format!("UPDATE {table} SET _description=$1::{description_cast}"),
                    &[SqlParam::Text(description.as_str())],
                    &mut |_| Ok(()),
                )?;
                Ok(())
            })?;
        } else {
            run(&format!(
                "UPDATE {table} SET _parameters=decode('4120','hex')"
            ))?;
        }
        ensure!(row()? == initial);
    }
    postgres_apply::recover(&client, artifact)?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    eprintln!(
        "PostgreSQL scheduled-job seeded first apply, repeat, exact text/blob drift refusal and recovery passed"
    );
    Ok(())
}

#[test]
#[ignore = "requires a prepared disposable Constant first-publication database"]
fn constant_first_apply_repeat_and_exact_recovery() -> Result<()> {
    use anyhow::Context;
    let database = std::env::var("IBCMD_RS_PG_TEST_DATABASE")?;
    let suffix = database
        .strip_prefix("ibcmd817_const_")
        .context("owned Constant lab required")?;
    ensure!(suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_hexdigit()));
    let client = PgClient::new(PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &database,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?);
    let source = client.with_session(read)?;
    let before = source.fingerprint()?;
    let profile = match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
        "83" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("unknown measured profile"),
    };
    let mut options = Options {
        bootstrap: BootstrapOptions {
            profile,
            ..Default::default()
        },
        recovery_root: std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
            .context("explicit recovery directory")?
            .into(),
        rehearse: true,
    };
    let staged = portable::plan_first(
        &source,
        &options.bootstrap,
        &StoredTimestamp::PostgreSql("2026-01-01T00:00:00.000000 AD".into()),
    )?;
    let groups = staged
        .initial_rows()
        .iter()
        .filter(|g| {
            g.rows().first().and_then(|row| row.last()) == Some(&InitialValue::ConstantRecordKey)
        })
        .collect::<Vec<_>>();
    ensure!(!groups.is_empty());
    let renderer = Renderer::new(63)?;
    let bot_queues = staged
        .created_tables()
        .iter()
        .filter(|table| table.name.starts_with("_EcsBotInQueue"))
        .collect::<Vec<_>>();
    if let Ok(expected) = std::env::var("IBCMD_RS_PG_TEST_BOT_COUNT") {
        ensure!(bot_queues.len() == expected.parse::<usize>()?);
    }
    let check_bot_queues = || -> Result<()> {
        client.with_session(|c| {
            for queue in &bot_queues {
                let name = queue.name.to_ascii_lowercase();
                ensure!(staged.initial_rows_for(&queue.name).is_none());
                let mut counts = Vec::new();
                query_on(
                    c,
                    &format!("SELECT count(*)::text FROM public.{}", renderer.identifier(&queue.name)?),
                    &[],
                    &mut |mut row| { counts.push(row.take_text(0)?); Ok(()) },
                )?;
                ensure!(counts == ["0"]);
                let mut indexes = Vec::new();
                query_on(c, "SELECT count(*)::text FROM pg_indexes WHERE schemaname='public' AND tablename=$1 AND indexdef LIKE 'CREATE UNIQUE INDEX %'", &[SqlParam::Text(&name)], &mut |mut row| { indexes.push(row.take_text(0)?); Ok(()) })?;
                ensure!(indexes == ["2"]);
            }
            Ok(())
        })
    };
    let sequence_tables = staged
        .created_tables()
        .iter()
        .filter(|table| {
            table
                .name
                .strip_prefix("_SeqB")
                .or_else(|| table.name.strip_prefix("_Seq"))
                .is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                })
        })
        .collect::<Vec<_>>();
    if let Ok(expected) = std::env::var("IBCMD_RS_PG_TEST_SEQUENCE_COUNT") {
        ensure!(
            sequence_tables.len()
                == expected
                    .parse::<usize>()?
                    .checked_mul(2)
                    .context("Sequence relation count overflow")?
        );
    }
    let journal_tables = staged
        .created_tables()
        .iter()
        .filter(|table| {
            table
                .name
                .strip_prefix("_DocumentJournal")
                .is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                })
        })
        .collect::<Vec<_>>();
    if let Ok(expected) = std::env::var("IBCMD_RS_PG_TEST_JOURNAL_COUNT") {
        ensure!(journal_tables.len() == expected.parse::<usize>()?);
    }
    let information_tables = staged
        .created_tables()
        .iter()
        .filter(|table| {
            ["_InfoRgOpt", "_InfoRgSL", "_InfoRgSF", "_InfoRg"]
                .iter()
                .any(|kind| {
                    table.name.strip_prefix(kind).is_some_and(|suffix| {
                        !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                    })
                })
        })
        .collect::<Vec<_>>();
    let verify_postimage =
        if let Ok(expected) = std::env::var("IBCMD_RS_PG_TEST_INFORMATION_REGISTER_COUNT") {
            ensure!(information_tables.len() == expected.parse::<usize>()?);
            true
        } else {
            false
        };
    let check_registration_tables = || -> Result<()> {
        client.with_session(|c| {
            for table in sequence_tables.iter().chain(&journal_tables).chain(&information_tables) {
                let name = table.name.to_ascii_lowercase();
                ensure!(staged.initial_rows_for(&table.name).is_none());
                let mut counts = Vec::new();
                query_on(c, &format!("SELECT count(*)::text FROM public.{}", renderer.identifier(&table.name)?), &[], &mut |mut row| { counts.push(row.take_text(0)?); Ok(()) })?;
                ensure!(counts == ["0"]);
                let mut indexes = Vec::new();
                query_on(c, "SELECT count(*)::text,count(*) FILTER (WHERE indexdef LIKE 'CREATE UNIQUE INDEX %')::text FROM pg_indexes WHERE schemaname='public' AND tablename=$1", &[SqlParam::Text(&name)], &mut |mut row| { indexes.push((row.take_text(0)?, row.take_text(1)?)); Ok(()) })?;
                ensure!(indexes==[(table.indexes.len().to_string(),table.indexes.iter().filter(|index| index.unique).count().to_string())]);
            }
            Ok(())
        })
    };
    let tables = groups
        .iter()
        .map(|g| Ok(format!("public.{}", renderer.identifier(g.table())?)))
        .collect::<Result<Vec<_>>>()?;
    let run = |sql: &str| -> Result<()> {
        client.with_session(|c| {
            query_on(c, sql, &[], &mut |_| Ok(()))?;
            Ok(())
        })
    };
    let rows = || -> Result<Vec<String>> {
        client.with_session(|c| {
            let mut out = Vec::new();
            for table in &tables {
                let mut result = Vec::new();
                query_on(
                    c,
                    &format!(
                        "SELECT encode(_recordkey::bytea,'hex'),row_to_json(n)::text FROM {table} n"
                    ),
                    &[],
                    &mut |mut row| {
                        ensure!(row.take_text(0)? == "31");
                        result.push(row.take_text(1)?);
                        Ok(())
                    },
                )?;
                ensure!(
                    result.len() == 1,
                    "one native singleton record per constant required"
                );
                out.push(result.remove(0));
            }
            Ok(out)
        })
    };
    let rehearsal = postgres_apply::apply(&client, &options)?;
    ensure!(!rehearsal.executed && client.with_session(read)?.fingerprint()? == before);
    options.rehearse = false;
    let apply = postgres_apply::apply(&client, &options)?;
    ensure!(apply.executed);
    let artifact = apply
        .recovery_dir
        .context("sealed constant recovery artifact")?;
    let initial = rows()?;
    check_bot_queues()?;
    check_registration_tables()?;
    if verify_postimage {
        first_publication_postimage::check(staged.output(), &client.with_session(read)?)?;
    }
    let after = client.with_session(read)?.fingerprint()?;
    ensure!(postgres_apply::apply(&client, &options)?.nothing_to_apply && rows()? == initial);
    check_bot_queues()?;
    check_registration_tables()?;
    if verify_postimage {
        first_publication_postimage::check(staged.output(), &client.with_session(read)?)?;
    }
    let table = &tables[0];
    let cast = renderer.column_type(groups[0].columns().last().unwrap())?;
    run(&format!(
        "UPDATE {table} SET _recordkey=decode('32','hex')::{cast}"
    ))?;
    ensure!(
        postgres_apply::recover(&client, &artifact).is_err()
            && client.with_session(read)?.fingerprint()? == after
    );
    run(&format!(
        "UPDATE {table} SET _recordkey=decode('31','hex')::{cast}"
    ))?;
    ensure!(rows()? == initial);
    postgres_apply::recover(&client, &artifact)?;
    ensure!(client.with_session(read)?.fingerprint()? == before);
    eprintln!(
        "PostgreSQL constants: {} populated singleton relations, {} empty Bot queues, repeat and guarded exact recovery",
        groups.len(),
        bot_queues.len()
    );
    Ok(())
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
    ensure!(!rehearsal.preserved_platform_state.is_empty());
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
    ensure!(applied.preserved_platform_state == rehearsal.preserved_platform_state);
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
