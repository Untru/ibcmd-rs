//! Public apply/recovery contract against a genuinely staged disposable SQL base.
use anyhow::Result;
use ibcmd_config_apply::{
    mssql_config_apply::{self, ConfigApplyOptions},
    portable, snapshot,
};
use ibcmd_mssql_live::{
    mssql_main_activation::{MainActivationRowSource, MainStorageRow},
    mssql_platform_profile::MssqlNativePlatformProfile,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::{ScriptVariables, SqlExec, SqlOptions};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};
#[path = "support/first_publication_postimage.rs"]
mod first_publication_postimage;
#[derive(Debug)]
struct UnusedActivation;
impl MainActivationRowSource for UnusedActivation {
    fn fetch_rows(
        &self,
        _: &SqlExec,
        _: &str,
        _: &str,
        _: &BTreeSet<String>,
    ) -> Result<Vec<MainStorageRow>> {
        anyhow::bail!("a first publication must not invoke existing activation")
    }
}

// Complete per-row binary XML is a verification-only serialization of every
// actual table/column, sorted in memory without relying on physical scan order.
fn all_database_rows(
    client: &dyn ibcmd_sql::SqlClient,
    database: &str,
) -> BTreeMap<String, Vec<String>> {
    let quoted = database.replace(']', "]]");
    let tables = client
        .query_rows(
            &format!("SELECT name FROM [{quoted}].sys.tables WHERE is_ms_shipped=0 ORDER BY name"),
            &[],
        )
        .unwrap();
    let mut result = BTreeMap::new();
    for table in tables {
        let name = table.text(0).unwrap();
        let escaped = name.replace(']', "]]");
        let rows=client.query_rows(&format!("USE [{quoted}]; SET QUOTED_IDENTIFIER ON; SELECT CONVERT(nvarchar(max),(SELECT r.* FOR XML PATH('row'),ELEMENTS XSINIL,BINARY BASE64,TYPE)) FROM dbo.[{escaped}] r"),&[]).unwrap();
        let mut values = rows
            .into_iter()
            .map(|r| r.text(0).unwrap().to_owned())
            .collect::<Vec<_>>();
        values.sort();
        result.insert(name.to_owned(), values);
    }
    result
}

#[test]
#[ignore = "requires an explicitly selected disposable own-created MSSQL first ExchangePlan stage"]
fn exchange_node_first_apply_repeat_exact_recovery_and_rowversion_drift_refusal() -> Result<()> {
    use anyhow::{Context, ensure};
    let database = std::env::var("IBCMD_TEST_SQL_SEED_DATABASE")?;
    let suffix = database
        .strip_prefix("ibcmd_rs_autonomy_817_")
        .context("owned lab database required")?;
    ensure!(suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_hexdigit()));
    let dir = PathBuf::from(
        std::env::var_os("IBCMD_TEST_SQL_SEED_DIRECTORY")
            .context("explicit disposable lab directory")?,
    );
    ensure!(dir.file_name().and_then(|name| name.to_str()) == Some(suffix));
    let profile = std::env::var("IBCMD_TEST_SQL_SEED_PROFILE")?;
    let (native, logical) = match profile.as_str() {
        "27" => (
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            BootstrapProfile::Platform83,
        ),
        "85" => (
            MssqlNativePlatformProfile::Platform8_5_1_1150,
            BootstrapProfile::Platform85,
        ),
        _ => anyhow::bail!("unknown measured profile"),
    };
    let sql = SqlExec::from_options(SqlOptions {
        trust_server_certificate: true,
        ..SqlOptions::integrated("localhost", None)
    })?;
    let client = sql.client().context("SQL Server client unavailable")?;
    let before = snapshot::mssql::read(client, &database)?;
    ensure!(before.validate()?.is_first_application());
    let plan = portable::plan_first(
        &before,
        &BootstrapOptions {
            profile: logical,
            ..Default::default()
        },
        &snapshot::StoredTimestamp::SqlServer("4026-12-02T10:00:00".into()),
    )?;
    let group = plan
        .initial_rows()
        .iter()
        .find(|group| {
            group
                .columns()
                .iter()
                .any(|column| column.sql_type == ibcmd_restructure::schema::SqlType::Timestamp)
        })
        .context("ExchangePlan node seed required")?;
    let table = group.table();
    ensure!(table.starts_with("_Node") && table[5..].bytes().all(|b| b.is_ascii_digit()));
    let prefix = format!("USE [{database}];");
    let current = || -> Result<Vec<u8>> {
        let rows = client.query_rows(
            &format!("{prefix}SELECT CONVERT(binary(8),_Version) FROM dbo.[{table}]"),
            &[],
        )?;
        ensure!(rows.len() == 1);
        Ok(rows[0].binary(0)?.to_vec())
    };
    let mut options = ConfigApplyOptions::new(
        &database,
        native,
        |_, _| anyhow::bail!("first publication has no extension adoption"),
        &UnusedActivation,
    );
    options.rehearse = true;
    options.recovery_dir = Some(dir.join("node-rehearsal"));
    mssql_config_apply::apply_staged_configuration(&sql, &options)?;
    ensure!(
        snapshot::mssql::read(client, &database)?.fingerprint()? == before.fingerprint()?
            && !dir.join("node-rehearsal/restore.sql").exists()
    );
    options.rehearse = false;
    options.recovery_dir = Some(dir.join("node-recovery"));
    let report = mssql_config_apply::apply_staged_configuration(&sql, &options)?;
    ensure!(report.executed);
    let artifact = report
        .recovery_dir
        .context("missing sealed Node recovery")?;
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(artifact.join("manifest.json"))?)?;
    let first = current()?;
    ensure!(manifest["generated_rowversions"][table] == serde_json::json!(first));
    let after = snapshot::mssql::read(client, &database)?.fingerprint()?;
    ensure!(
        mssql_config_apply::apply_staged_configuration(&sql, &options)?.nothing_to_apply
            && current()? == first
            && snapshot::mssql::read(client, &database)?.fingerprint()? == after
    );
    let restore = fs::read_to_string(artifact.join("restore.sql"))?;
    client.run_script(&restore, ScriptVariables::Refuse)?;
    ensure!(snapshot::mssql::read(client, &database)?.fingerprint()? == before.fingerprint()?);
    // A second genuine publication must capture a fresh server token. A
    // no-op update changes that token even when every visible field matches.
    options.recovery_dir = Some(dir.join("node-drift-recovery"));
    let report = mssql_config_apply::apply_staged_configuration(&sql, &options)?;
    ensure!(report.executed);
    let artifact = report
        .recovery_dir
        .context("missing second sealed Node recovery")?;
    let version = current()?;
    ensure!(version != first);
    let restore = fs::read_to_string(artifact.join("restore.sql"))?;
    client.execute(
        &format!("{prefix}UPDATE dbo.[{table}] SET _Code=_Code;"),
        &[],
    )?;
    let drift = current()?;
    ensure!(drift != version);
    let changed = all_database_rows(client, &database);
    let error = client
        .run_script(&restore, ScriptVariables::Refuse)
        .unwrap_err();
    ensure!(
        format!("{error:#}").contains("recovery would discard changed application records"),
        "{error:#}"
    );
    ensure!(current()? == drift && all_database_rows(client, &database) == changed);
    fs::write(
        dir.join("node-api-contract-passed.json"),
        serde_json::to_vec_pretty(
            &serde_json::json!({"profile":profile,"exact_recovery":true,"no_op_update_refused":true,"repeat_unchanged":true,"server_rowversion_capture":true,"rehearsal":true}),
        )?,
    )?;
    Ok(())
}

#[test]
#[ignore = "requires explicitly prepared disposable ScheduledJob first publication database"]
fn scheduled_job_first_apply_repeat_and_exact_recovery() -> Result<()> {
    use anyhow::{Context, ensure};
    let database = std::env::var("IBCMD_TEST_SQL_SEED_DATABASE")?;
    let suffix = database
        .strip_prefix("ibcmd_rs_autonomy_817_")
        .context("owned lab database required")?;
    ensure!(suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_hexdigit()));
    let dir = PathBuf::from(
        std::env::var_os("IBCMD_TEST_SQL_SEED_DIRECTORY").context("explicit lab directory")?,
    );
    ensure!(dir.file_name().and_then(|name| name.to_str()) == Some(suffix));
    let (native, logical) = match std::env::var("IBCMD_TEST_SQL_SEED_PROFILE")?.as_str() {
        "27" => (
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            BootstrapProfile::Platform83,
        ),
        "85" => (
            MssqlNativePlatformProfile::Platform8_5_1_1150,
            BootstrapProfile::Platform85,
        ),
        _ => anyhow::bail!("unknown measured platform profile"),
    };
    let sql = SqlExec::from_options(SqlOptions {
        trust_server_certificate: true,
        ..SqlOptions::integrated("localhost", None)
    })?;
    let client = sql.client().context("SQL client unavailable")?;
    let before = snapshot::mssql::read(client, &database)?;
    ensure!(before.validate()?.is_first_application());
    let before_fingerprint = before.fingerprint()?;
    let plan = portable::plan_first(
        &before,
        &BootstrapOptions {
            profile: logical,
            ..Default::default()
        },
        &snapshot::StoredTimestamp::SqlServer("4026-12-02T10:00:00".into()),
    )?;
    let group = plan
        .initial_rows()
        .iter()
        .find(|g| {
            g.rows().iter().flatten().any(|v| {
                matches!(
                    v,
                    ibcmd_restructure::initial::InitialValue::GeneratedBinary16(_)
                )
            })
        })
        .context("predefined scheduled job seed required")?;
    use ibcmd_restructure::initial::InitialValue;
    let [
        _,
        InitialValue::Text(description),
        InitialValue::Text(key),
        ..,
    ] = group.rows()[0].as_slice()
    else {
        anyhow::bail!("invalid scheduled-job seed text shape");
    };
    let description_hex = description
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .map(|byte| format!("{byte:02X}"))
        .collect::<String>();
    let description_reset = format!("_Description=CONVERT(nvarchar(max),0x{description_hex})");
    let table = group.table();
    ensure!(table.strip_prefix("_ScheduledJobs").is_some_and(
        |suffix| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
    ));
    let prefix = format!("USE [{database}];");
    let current = || -> Result<String> {
        let rows=client.query_rows(&format!("{prefix}SELECT CONVERT(nvarchar(max),(SELECT j.* FOR XML PATH('row'),ELEMENTS XSINIL,BINARY BASE64,TYPE)) FROM dbo.[{table}] j"),&[])?;
        ensure!(rows.len() == 1);
        Ok(rows[0].text(0)?.to_owned())
    };
    let mut options = ConfigApplyOptions::new(
        &database,
        native,
        |_, _| anyhow::bail!("first publication has no extension adoption"),
        &UnusedActivation,
    );
    options.rehearse = true;
    options.recovery_dir = Some(dir.join("scheduled-job-rehearsal"));
    mssql_config_apply::apply_staged_configuration(&sql, &options)?;
    ensure!(snapshot::mssql::read(client, &database)?.fingerprint()? == before_fingerprint);
    options.rehearse = false;
    options.recovery_dir = Some(dir.join("scheduled-job-recovery"));
    let applied = mssql_config_apply::apply_staged_configuration(&sql, &options)?;
    ensure!(applied.executed);
    let artifact = applied
        .recovery_dir
        .context("sealed job recovery artifact")?;
    let restore = fs::read_to_string(artifact.join("restore.sql"))?;
    let actual = current()?;
    let rows=client.query_rows(&format!("{prefix}SELECT _Description,_JobKey,CONVERT(varchar(max),_Parameters,2),CONVERT(varchar(20),_RestartCount),CONVERT(varchar(20),_RestartPeriod) FROM dbo.[{table}]"),&[])?;
    ensure!(
        rows.len() == 1
            && rows[0].text(0)? == description.as_str()
            && rows[0].text(1)? == key.as_str()
            && rows[0].text(2)? == "4120"
            && rows[0].text(3)? == "7"
            && rows[0].text(4)? == "25"
    );
    let after = snapshot::mssql::read(client, &database)?.fingerprint()?;
    ensure!(
        mssql_config_apply::apply_staged_configuration(&sql, &options)?.nothing_to_apply
            && current()? == actual
    );
    for (change, reset) in [
        ("_Description=_Description+N' '", description_reset.as_str()),
        (
            "_Parameters=CONVERT(varbinary(max),_Parameters)+0x00",
            "_Parameters=0x4120",
        ),
    ] {
        client.execute(&format!("{prefix}UPDATE dbo.[{table}] SET {change}"), &[])?;
        let drift = current()?;
        ensure!(drift != actual);
        ensure!(
            client
                .run_script(&restore, ScriptVariables::Refuse)
                .is_err()
                && current()? == drift
                && snapshot::mssql::read(client, &database)?.fingerprint()? == after
        );
        client.execute(&format!("{prefix}UPDATE dbo.[{table}] SET {reset}"), &[])?;
        ensure!(current()? == actual);
    }
    client.run_script(&restore, ScriptVariables::Refuse)?;
    ensure!(snapshot::mssql::read(client, &database)?.fingerprint()? == before_fingerprint);
    eprintln!(
        "MSSQL scheduled-job seeded apply, exact text/blob drift refusal, repeat and recovery passed"
    );
    Ok(())
}

#[test]
#[ignore = "requires a prepared disposable Constant first-publication database"]
fn constant_first_apply_repeat_and_exact_recovery() -> Result<()> {
    use anyhow::{Context, ensure};
    use ibcmd_restructure::initial::InitialValue;
    let database = std::env::var("IBCMD_TEST_SQL_SEED_DATABASE")?;
    let suffix = database
        .strip_prefix("ibcmd_rs_autonomy_817_")
        .context("owned Constant lab required")?;
    ensure!(suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_hexdigit()));
    let directory = PathBuf::from(
        std::env::var_os("IBCMD_TEST_SQL_SEED_DIRECTORY").context("explicit recovery directory")?,
    );
    ensure!(directory.file_name().and_then(|s| s.to_str()) == Some(suffix));
    let (native, profile) = match std::env::var("IBCMD_TEST_SQL_SEED_PROFILE")?.as_str() {
        "27" => (
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            BootstrapProfile::Platform83,
        ),
        "85" => (
            MssqlNativePlatformProfile::Platform8_5_1_1150,
            BootstrapProfile::Platform85,
        ),
        _ => anyhow::bail!("unknown measured profile"),
    };
    let sql = SqlExec::from_options(SqlOptions {
        trust_server_certificate: true,
        ..SqlOptions::integrated("localhost", None)
    })?;
    let client = sql.client().context("SQL client unavailable")?;
    let source = snapshot::mssql::read(client, &database)?;
    let before = source.fingerprint()?;
    let plan = portable::plan_first(
        &source,
        &BootstrapOptions {
            profile,
            ..Default::default()
        },
        &snapshot::StoredTimestamp::SqlServer("4026-12-02T10:00:00".into()),
    )?;
    let groups = plan
        .initial_rows()
        .iter()
        .filter(|g| {
            g.rows().first().and_then(|row| row.last()) == Some(&InitialValue::ConstantRecordKey)
        })
        .collect::<Vec<_>>();
    ensure!(!groups.is_empty());
    let prefix = format!("USE [{database}];");
    let bot_queues = plan
        .created_tables()
        .iter()
        .filter(|table| table.name.starts_with("_EcsBotInQueue"))
        .collect::<Vec<_>>();
    if let Ok(expected) = std::env::var("IBCMD_TEST_SQL_SEED_BOT_COUNT") {
        ensure!(bot_queues.len() == expected.parse::<usize>()?);
    }
    let check_bot_queues = || -> Result<()> {
        for queue in &bot_queues {
            ensure!(
                queue.name.strip_prefix("_EcsBotInQueue").is_some_and(
                    |suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                )
            );
            ensure!(plan.initial_rows_for(&queue.name).is_none());
            let result = client.query_rows(
                &format!(
                    "{prefix}SELECT CONVERT(varchar(20),COUNT(*)) FROM dbo.[{}]",
                    queue.name
                ),
                &[],
            )?;
            ensure!(result.len() == 1 && result[0].text(0)? == "0");
            let result = client.query_rows(&format!("{prefix}SELECT CONVERT(varchar(20),COUNT(*)) FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.{}') AND is_unique=1",queue.name),&[])?;
            ensure!(result.len() == 1 && result[0].text(0)? == "2");
        }
        Ok(())
    };
    let sequence_tables = plan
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
    if let Ok(expected) = std::env::var("IBCMD_TEST_SQL_SEED_SEQUENCE_COUNT") {
        ensure!(
            sequence_tables.len()
                == expected
                    .parse::<usize>()?
                    .checked_mul(2)
                    .context("Sequence relation count overflow")?
        );
    }
    let journal_tables = plan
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
    if let Ok(expected) = std::env::var("IBCMD_TEST_SQL_SEED_JOURNAL_COUNT") {
        ensure!(journal_tables.len() == expected.parse::<usize>()?);
    }
    let information_tables = plan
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
        if let Ok(expected) = std::env::var("IBCMD_TEST_SQL_SEED_INFORMATION_REGISTER_COUNT") {
            ensure!(information_tables.len() == expected.parse::<usize>()?);
            true
        } else {
            false
        };
    let check_registration_tables = || -> Result<()> {
        for table in sequence_tables
            .iter()
            .chain(&journal_tables)
            .chain(&information_tables)
        {
            ensure!(plan.initial_rows_for(&table.name).is_none());
            let counts = client.query_rows(
                &format!(
                    "{prefix}SELECT CONVERT(varchar(20),COUNT(*)) FROM dbo.[{}]",
                    table.name
                ),
                &[],
            )?;
            ensure!(counts.len() == 1 && counts[0].text(0)? == "0");
            let indexes = client.query_rows(&format!("{prefix}SELECT CONVERT(varchar(20),COUNT(*)),CONVERT(varchar(20),COALESCE(SUM(CONVERT(int,is_unique)),0)) FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.{}') AND index_id>0", table.name), &[])?;
            ensure!(
                indexes.len() == 1
                    && indexes[0].text(0)? == table.indexes.len().to_string()
                    && indexes[0].text(1)?
                        == table
                            .indexes
                            .iter()
                            .filter(|index| index.unique)
                            .count()
                            .to_string()
            );
        }
        Ok(())
    };
    let tables = groups
        .iter()
        .map(|g| {
            ensure!(g.table().strip_prefix("_Const").is_some_and(
                |suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            ));
            Ok(format!("dbo.[{}]", g.table()))
        })
        .collect::<Result<Vec<_>>>()?;
    let rows = || -> Result<Vec<String>> {
        let mut out = Vec::new();
        for table in &tables {
            let result=client.query_rows(&format!("{prefix}SELECT CONVERT(varchar(2),_RecordKey,2),CONVERT(nvarchar(max),(SELECT n.* FOR XML PATH('row'),ELEMENTS XSINIL,BINARY BASE64,TYPE)) FROM {table} n"),&[])?;
            ensure!(result.len() == 1 && result[0].text(0)? == "31");
            out.push(result[0].text(1)?.to_owned());
        }
        Ok(out)
    };
    let mut options = ConfigApplyOptions::new(
        &database,
        native,
        |_, _| anyhow::bail!("first publication has no extension adoption"),
        &UnusedActivation,
    );
    options.rehearse = true;
    options.recovery_dir = Some(directory.join("constant-rehearsal"));
    mssql_config_apply::apply_staged_configuration(&sql, &options)?;
    ensure!(snapshot::mssql::read(client, &database)?.fingerprint()? == before);
    options.rehearse = false;
    options.recovery_dir = Some(directory.join("constant-recovery"));
    let apply = mssql_config_apply::apply_staged_configuration(&sql, &options)?;
    ensure!(apply.executed);
    let artifact = apply
        .recovery_dir
        .context("sealed constant recovery artifact")?;
    let restore = fs::read_to_string(artifact.join("restore.sql"))?;
    let initial = rows()?;
    check_bot_queues()?;
    check_registration_tables()?;
    if verify_postimage {
        first_publication_postimage::check(
            plan.output(),
            &snapshot::mssql::read(client, &database)?,
        )?;
    }
    let after = snapshot::mssql::read(client, &database)?.fingerprint()?;
    ensure!(
        mssql_config_apply::apply_staged_configuration(&sql, &options)?.nothing_to_apply
            && rows()? == initial
    );
    check_bot_queues()?;
    check_registration_tables()?;
    if verify_postimage {
        first_publication_postimage::check(
            plan.output(),
            &snapshot::mssql::read(client, &database)?,
        )?;
    }
    let table = &tables[0];
    client.execute(&format!("{prefix}UPDATE {table} SET _RecordKey=0x32"), &[])?;
    ensure!(
        client
            .run_script(&restore, ScriptVariables::Refuse)
            .is_err()
            && snapshot::mssql::read(client, &database)?.fingerprint()? == after
    );
    client.execute(&format!("{prefix}UPDATE {table} SET _RecordKey=0x31"), &[])?;
    ensure!(rows()? == initial);
    client.run_script(&restore, ScriptVariables::Refuse)?;
    ensure!(snapshot::mssql::read(client, &database)?.fingerprint()? == before);
    eprintln!(
        "MSSQL constants: {} populated singleton relations, {} empty Bot queues, repeat and guarded exact recovery",
        groups.len(),
        bot_queues.len()
    );
    Ok(())
}

#[test]
#[ignore = "requires externally prepared own disposable enum stage and exact F lab environment"]
fn genuine_seed_first_rehearsal_apply_repeat_metadata_refusal_and_exact_recovery() {
    let database =
        std::env::var("IBCMD_TEST_SQL_SEED_DATABASE").expect("owned disposable database");
    let suffix = database
        .strip_prefix("ibcmd_rs_autonomy_817_")
        .expect("owned lab prefix");
    assert_eq!(suffix.len(), 8);
    assert!(suffix.bytes().all(|b| b.is_ascii_hexdigit()));
    let dir = PathBuf::from(
        std::env::var_os("IBCMD_TEST_SQL_SEED_DIRECTORY").expect("owned F directory"),
    );
    assert_eq!(
        dir.parent().unwrap(),
        std::path::Path::new("F:/ibcmd-autonomy-817/sql")
    );
    assert_eq!(dir.file_name().unwrap().to_str().unwrap(), suffix);
    let profile = std::env::var("IBCMD_TEST_SQL_SEED_PROFILE").unwrap();
    let (native, logical) = match profile.as_str() {
        "27" => (
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            BootstrapProfile::Platform83,
        ),
        "85" => (
            MssqlNativePlatformProfile::Platform8_5_1_1150,
            BootstrapProfile::Platform85,
        ),
        _ => panic!("unknown measured profile"),
    };
    let sql = SqlExec::from_options(SqlOptions {
        trust_server_certificate: true,
        ..SqlOptions::integrated("localhost", None)
    })
    .unwrap();
    let client = sql.client().unwrap();
    let before = snapshot::mssql::read(client, &database).unwrap();
    assert!(before.validate().unwrap().is_first_application());
    let plan = portable::plan_first(
        &before,
        &BootstrapOptions {
            profile: logical,
            ..Default::default()
        },
        &snapshot::StoredTimestamp::SqlServer("4026-12-02T10:00:00".into()),
    )
    .unwrap();
    assert_eq!(plan.initial_rows().len(), 2);
    assert_eq!(
        plan.initial_rows()
            .iter()
            .map(|r| r.rows().len())
            .sum::<usize>(),
        3
    );
    let first_table = plan
        .initial_rows()
        .iter()
        .find(|r| !r.rows().is_empty())
        .unwrap()
        .table();
    let mut options = ConfigApplyOptions::new(
        &database,
        native,
        |_, _| anyhow::bail!("first publication has no extension adoption"),
        &UnusedActivation,
    );
    options.dry_run = true;
    options.recovery_dir = Some(dir.join("dry"));
    mssql_config_apply::apply_staged_configuration(&sql, &options).unwrap();
    assert!(!options.recovery_dir.as_ref().unwrap().exists());
    options.dry_run = false;
    options.rehearse = true;
    options.recovery_dir = Some(dir.join("rehearsal"));
    mssql_config_apply::apply_staged_configuration(&sql, &options).unwrap();
    assert!(!dir.join("rehearsal/restore.sql").exists());
    assert_eq!(
        snapshot::mssql::read(client, &database)
            .unwrap()
            .fingerprint()
            .unwrap(),
        before.fingerprint().unwrap()
    );
    options.rehearse = false;
    options.recovery_dir = Some(dir.join("recovery"));
    let report = mssql_config_apply::apply_staged_configuration(&sql, &options).unwrap();
    assert!(report.executed);
    let artifact = report.recovery_dir.unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(artifact.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["schema_version"], 2);
    assert_eq!(manifest["state"], "sealed_before_commit");
    assert!(artifact.join("commit-confirmed.json").is_file());
    for group in plan.initial_rows() {
        let table = group.table();
        let rows=client.query_rows(&format!("SELECT CONVERT(varchar(32),_IDRRef,2),CONVERT(varchar(20),_EnumOrder) FROM [{database}].dbo.[{table}] ORDER BY _EnumOrder"),&[]).unwrap();
        assert_eq!(rows.len(), group.rows().len());
        for (row, expected) in rows.iter().zip(group.rows()) {
            let ibcmd_restructure::initial::InitialValue::Reference(id) = expected[0] else {
                panic!("typed reference expected")
            };
            let hex = id.iter().map(|b| format!("{b:02X}")).collect::<String>();
            assert_eq!(row.text(0).unwrap(), hex);
            let ibcmd_restructure::initial::InitialValue::UnsignedDecimal(n) = expected[1] else {
                panic!("typed ordinal expected")
            };
            assert_eq!(row.text(1).unwrap(), n.to_string());
        }
    }
    let applied = snapshot::mssql::read(client, &database).unwrap();
    let repeated = mssql_config_apply::apply_staged_configuration(&sql, &options).unwrap();
    assert!(repeated.nothing_to_apply);
    assert_eq!(
        applied.fingerprint().unwrap(),
        snapshot::mssql::read(client, &database)
            .unwrap()
            .fingerprint()
            .unwrap()
    );
    let restore = fs::read_to_string(artifact.join("restore.sql")).unwrap();
    let prefix = format!("USE [{database}];");
    // Execute only the read/lock/assert prefix, ending in ROLLBACK. Even a
    // failed admission test cannot reach the artifact's persistent writes.
    let admission = restore.split_once("DELETE FROM dbo.Config;").unwrap().0;
    let admission = format!(
        "{admission}ROLLBACK TRANSACTION; END TRY BEGIN CATCH IF @@TRANCOUNT>0 ROLLBACK TRANSACTION; THROW; END CATCH;"
    );
    client
        .run_script(&admission, ScriptVariables::Refuse)
        .unwrap();
    let offset = client
        .query_rows(&format!("{prefix}SELECT Offset FROM dbo._YearOffset"), &[])
        .unwrap();
    assert_eq!(offset.len(), 1);
    let offset = offset[0].i64(0).unwrap();
    client
        .execute(
            &format!("{prefix}UPDATE dbo._YearOffset SET Offset={};", offset + 1),
            &[],
        )
        .unwrap();
    let drifted = all_database_rows(client, &database);
    let error = client
        .run_script(&admission, ScriptVariables::Refuse)
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("_YearOffset changed since the plan was made"),
        "{error:#}"
    );
    assert_eq!(drifted, all_database_rows(client, &database));
    client
        .execute(
            &format!("{prefix}UPDATE dbo._YearOffset SET Offset={offset};"),
            &[],
        )
        .unwrap();
    client.execute(&format!("{prefix}INSERT dbo.ConfigCASSave(FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) VALUES(N'ibcmd-row-state-contract','4026-12-02T10:00:00','4026-12-02T10:00:00',0,1,0x00,0);"),&[]).unwrap();
    let drifted = all_database_rows(client, &database);
    let error = client
        .run_script(&admission, ScriptVariables::Refuse)
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("first publication found existing extension state"),
        "{error:#}"
    );
    assert_eq!(drifted, all_database_rows(client, &database));
    client.execute(&format!("{prefix}DELETE FROM dbo.ConfigCASSave WHERE FileName=N'ibcmd-row-state-contract' AND PartNo=0;"),&[]).unwrap();
    client
        .run_script(&admission, ScriptVariables::Refuse)
        .unwrap();
    // A benign index annotation is real persistent metadata, not row drift.
    let index = plan
        .created_tables()
        .iter()
        .find(|t| t.name == first_table)
        .unwrap()
        .indexes
        .first()
        .unwrap()
        .name
        .clone();
    client.execute(&format!("{prefix}EXEC sys.sp_addextendedproperty @name=N'recovery-contract',@value=N'benign',@level0type=N'SCHEMA',@level0name=N'dbo',@level1type=N'TABLE',@level1name=N'{first_table}',@level2type=N'INDEX',@level2name=N'{index}';"),&[]).unwrap();
    let changed = snapshot::mssql::read(client, &database).unwrap();
    let error = client
        .run_script(&restore, ScriptVariables::Refuse)
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("physical generation or complete catalog definition changed"),
        "{error:#}"
    );
    assert_eq!(
        changed.fingerprint().unwrap(),
        snapshot::mssql::read(client, &database)
            .unwrap()
            .fingerprint()
            .unwrap()
    );
    client.execute(&format!("{prefix}EXEC sys.sp_dropextendedproperty @name=N'recovery-contract',@level0type=N'SCHEMA',@level0name=N'dbo',@level1type=N'TABLE',@level1name=N'{first_table}',@level2type=N'INDEX',@level2name=N'{index}';"),&[]).unwrap();
    client
        .run_script(&restore, ScriptVariables::Refuse)
        .unwrap();
    assert_eq!(
        before.fingerprint().unwrap(),
        snapshot::mssql::read(client, &database)
            .unwrap()
            .fingerprint()
            .unwrap()
    );
    fs::write(dir.join("api-contract-passed.json"),serde_json::to_vec_pretty(&serde_json::json!({"profile":profile,"rehearsal_no_executable_recovery":true,"first_seed_exact":true,"repeat_unchanged":true,"metadata_refusal":true,"offset_row_state_refusal":true,"extension_row_state_refusal":true,"row_state_full_database_preserved":true,"recovery_configuration_exact":true,"verified_commit_receipt":true})).unwrap()).unwrap();
}
