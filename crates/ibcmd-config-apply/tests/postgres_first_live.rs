//! Explicit opt-in: clone an own-created small, staged local fixture to one
//! uniquely named database; never modify the template. No platform process.
use anyhow::{Context, Result, ensure};
use ibcmd_config_apply::{
    config_repair,
    postgres_apply::{self, Options},
    snapshot::postgres::read,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::{
    SqlClient, SqlParam, SqlValue,
    postgres::{PgClient, PgTarget},
};
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn exact_command(client: &PgClient, statement: &str, tag: &str) -> Result<()> {
    client.with_session(|connection| {
        let tags =
            connection.query_with_tags(statement, &mut |_| anyhow::bail!("unexpected SQL row"))?;
        ensure!(tags == [tag], "missing PostgreSQL fixture command receipt");
        Ok(())
    })
}

struct Fixture<'a> {
    admin: &'a PgClient,
    database: String,
    scratch: PathBuf,
    cleaned: bool,
}

impl Fixture<'_> {
    fn cleanup(&mut self) -> Result<()> {
        exact_command(
            self.admin,
            &format!("DROP DATABASE IF EXISTS \"{}\"", self.database),
            "DROP DATABASE",
        )?;
        ensure!(
            self.admin.query_scalar(
                "SELECT count(*) FROM pg_catalog.pg_database WHERE datname::pg_catalog.text=$1",
                &[SqlParam::Text(&self.database)]
            )? == Some(SqlValue::Int(0)),
            "owned fixture database remains"
        );
        if self.scratch.exists() {
            for dir in std::fs::read_dir(&self.scratch)? {
                let dir = dir?;
                let name = dir.file_name();
                ensure!(
                    dir.file_type()?.is_dir()
                        && name.to_string_lossy().starts_with("postgres-first-"),
                    "unexpected test preimage directory"
                );
                for name in [
                    "rows.pack",
                    "manifest.json",
                    "postimage.json",
                    "first-metadata-postimage.json",
                ] {
                    let path = dir.path().join(name);
                    if path.exists() {
                        ensure!(
                            std::fs::symlink_metadata(&path)?.file_type().is_file(),
                            "unexpected test preimage entry"
                        );
                        std::fs::remove_file(path)?;
                    }
                }
                std::fs::remove_dir(dir.path())?;
            }
            std::fs::remove_dir(&self.scratch)?;
        }
        ensure!(!self.scratch.exists(), "fixture scratch remains");
        self.cleaned = true;
        Ok(())
    }
}

impl Drop for Fixture<'_> {
    fn drop(&mut self) {
        if !self.cleaned
            && let Err(error) = self.cleanup()
        {
            eprintln!("owned fixture {} cleanup failed: {error:#}", self.database);
        }
    }
}

fn require_preimages(path: &Path) -> Result<()> {
    for name in ["manifest.json", "rows.pack", "postimage.json"] {
        ensure!(
            path.join(name).is_file(),
            "publication preimage is missing {name}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires explicitly configured local disposable staged fixture and ordinary clone/catalog permissions"]
fn first_apply_rehearse_repeat_and_preserve_fixture() -> Result<()> {
    let server = std::env::var("IBCMD_RS_PG_TEST_SERVER")?;
    let user = std::env::var("IBCMD_RS_PG_TEST_USER")?;
    let password = std::env::var("IBCMD_RS_PG_TEST_PASSWORD").ok();
    let template = std::env::var("IBCMD_RS_PG_TEST_DATABASE")?;
    ensure!(
        template.starts_with("ibcmd_")
            && template
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == b'_'),
        "explicit disposable ibcmd_ fixture required"
    );
    let target = PgTarget::new(&server, "postgres", Some(&user), password.as_deref())?;
    ensure!(
        target
            .host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        "numeric loopback PostgreSQL fixture required"
    );
    let profile = match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
        "83" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("expected explicit 83 or 85 fixture profile"),
    };
    let admin = PgClient::new(target.clone());
    let name = format!("ibcmd_871_{}", Uuid::new_v4().simple());
    let scratch = std::env::temp_dir().join(&name);
    ensure!(!scratch.exists(), "owned test scratch already exists");
    let mut fixture = Fixture {
        admin: &admin,
        database: name.clone(),
        scratch: scratch.clone(),
        cleaned: false,
    };
    exact_command(
        &admin,
        &format!("CREATE DATABASE \"{name}\" TEMPLATE \"{template}\""),
        "CREATE DATABASE",
    )?;
    let client = PgClient::new(PgTarget {
        database: name,
        ..target
    });
    let result = (|| {
        let before = client.with_session(read)?;
        ensure!(
            before.validate()?.is_first_application(),
            "fixture is not a complete first stage"
        );
        let mut options = Options {
            bootstrap: Some(BootstrapOptions {
                profile,
                ..Default::default()
            }),
            recovery_root: scratch.clone(),
            rehearse: true,
        };
        let rehearsal = postgres_apply::apply(&client, &options)?;
        ensure!(rehearsal.rehearsal && !rehearsal.executed && !rehearsal.nothing_to_apply);
        ensure!(rehearsal.recovery_dir.is_none());
        ensure!(client.with_session(read)?.fingerprint()? == before.fingerprint()?);
        ensure!(
            std::fs::read_dir(&scratch)?.next().is_none(),
            "rehearsal left preimages"
        );
        options.rehearse = false;
        let applied = postgres_apply::apply(&client, &options)?;
        ensure!(applied.executed && !applied.nothing_to_apply);
        require_preimages(
            applied
                .recovery_dir
                .as_deref()
                .context("missing committed preimages")?,
        )?;
        let output = client.with_session(read)?;
        ensure!(output.staged.is_empty() && !output.active.is_empty());
        output.validate()?;
        if applied.created_tables == 0 {
            let artifact = applied
                .recovery_dir
                .as_deref()
                .context("missing first recovery")?;
            postgres_apply::recover(&client, artifact)?;
            ensure!(
                client.with_session(read)?.fingerprint()? == before.fingerprint()?,
                "metadata inverse did not restore the original stage"
            );
            ensure!(postgres_apply::apply(&client, &options)?.executed);
        }
        let settled = client.with_session(read)?.fingerprint()?;
        let repeat = postgres_apply::apply(&client, &options)?;
        ensure!(repeat.nothing_to_apply && !repeat.executed && repeat.recovery_dir.is_none());
        ensure!(client.with_session(read)?.fingerprint()? == settled);
        Ok(())
    })();
    drop(client);
    fixture.cleanup()?;
    result
}

/// Restore the independently captured, clean-room interrupted generation into
/// a disposable template before invoking this test. The test clones it once,
/// leaving the original capture and template untouched, even on failure.
#[test]
#[ignore = "requires a restored clean-room Enum first-interruption PostgreSQL capture on loopback"]
fn first_repair_resume_and_preserve_captured_enums() -> Result<()> {
    captured_enum_control(EnumControl::Recover)
}

#[test]
#[ignore = "requires a restored populated clean-room Enum first-interruption PostgreSQL capture on loopback"]
fn first_repair_refuses_partial_captured_enums() -> Result<()> {
    captured_enum_control(EnumControl::Partial)
}

#[test]
#[ignore = "requires a restored populated clean-room Enum first-interruption PostgreSQL capture on loopback"]
fn first_repair_refuses_changed_captured_enums() -> Result<()> {
    captured_enum_control(EnumControl::Changed)
}

#[test]
#[ignore = "requires a restored populated clean-room Enum first-interruption PostgreSQL capture on loopback"]
fn first_repair_refuses_all_missing_captured_enums() -> Result<()> {
    captured_enum_control(EnumControl::Missing)
}

#[derive(PartialEq, Eq)]
enum EnumControl {
    Recover,
    Partial,
    Changed,
    Missing,
}

fn captured_enum_control(control: EnumControl) -> Result<()> {
    use ibcmd_restructure_engine::restructure::storage;
    use std::collections::BTreeSet;

    let server = std::env::var("IBCMD_RS_PG_TEST_SERVER")?;
    let user = std::env::var("IBCMD_RS_PG_TEST_USER")?;
    let password = std::env::var("IBCMD_RS_PG_TEST_PASSWORD").ok();
    let template = std::env::var("IBCMD_RS_PG_TEST_DATABASE")?;
    ensure!(
        template.starts_with("ibcmd_")
            && template
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    );
    let target = PgTarget::new(&server, "postgres", Some(&user), password.as_deref())?;
    ensure!(target.host.parse::<std::net::IpAddr>()?.is_loopback());
    let profile = match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
        "83" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("expected explicit 83 or 85 fixture profile"),
    };
    let admin = PgClient::new(target.clone());
    let name = format!("ibcmd_884_{}", Uuid::new_v4().simple());
    println!("owned repair clone: {name}");
    let scratch = std::env::temp_dir().join(&name);
    ensure!(!scratch.exists(), "owned test scratch already exists");
    ensure!(
        admin.query_scalar(
            "SELECT count(*) FROM pg_catalog.pg_database WHERE datname::pg_catalog.text=$1",
            &[SqlParam::Text(&name)],
        )? == Some(SqlValue::Int(0)),
        "owned test database name already exists"
    );
    exact_command(
        &admin,
        &format!("CREATE DATABASE \"{name}\" TEMPLATE \"{template}\""),
        "CREATE DATABASE",
    )?;
    let mut fixture = Fixture {
        admin: &admin,
        database: name.clone(),
        scratch: scratch.clone(),
        cleaned: false,
    };
    let client = PgClient::new(PgTarget {
        database: name,
        ..target
    });
    let result = (|| {
        let relation_names = || -> Result<BTreeSet<String>> {
            let mut names = BTreeSet::new();
            client.read_rows("SELECT c.relname::text FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind='r'", &[], &mut |row| {
                ensure!(names.insert(row.text(0)?.to_owned()), "duplicate relation name");
                Ok(())
            })?;
            Ok(names)
        };
        let before = client.with_session(read)?;
        let before_names = relation_names()?;
        let pending = before_names
            .iter()
            .filter(|name| name.ends_with("ng"))
            .cloned()
            .collect::<BTreeSet<_>>();
        ensure!(
            pending == BTreeSet::from(["_enum53ng".into(), "_enum54ng".into()]),
            "wrong captured interruption cohort"
        );
        let read_values = |pending: bool| -> Result<Vec<(Vec<u8>, i64)>> {
            let relation = if pending { "_enum54ng" } else { "_enum54" };
            let query = format!(
                "SELECT _idrref, _enumorder::bigint FROM public.{relation} ORDER BY _enumorder"
            );
            let mut values = Vec::new();
            client.read_rows(&query, &[], &mut |row| {
                values.push((row.binary(0)?.to_vec(), row.i64(1)?));
                Ok(())
            })?;
            Ok(values)
        };
        let pending_values = read_values(true)?;
        let expected_pending: usize = std::env::var("IBCMD_RS_PG_TEST_REPAIR_ROWS")?.parse()?;
        ensure!(pending_values.len() == expected_pending && matches!(expected_pending, 0 | 3));
        ensure!(
            before.schema_storage.len() == 1
                && before.schema_storage[0].status == storage::STATUS_CREATED
        );
        if control != EnumControl::Recover {
            ensure!(
                expected_pending == 3,
                "negative control requires populated capture"
            );
            // The clone is proof-owned; change only its ordinary generated
            // Enum record. The independent original and restored template
            // remain untouched by this single negative-test mutation.
            let (mutation, count) = match control {
                EnumControl::Partial => ("DELETE FROM public._enum54ng WHERE _enumorder=2", 1),
                EnumControl::Changed => (
                    "UPDATE public._enum54ng SET _enumorder=3 WHERE _enumorder=2",
                    1,
                ),
                EnumControl::Missing => (
                    "DELETE FROM public._enum54ng WHERE _enumorder IN (0,1,2)",
                    3,
                ),
                EnumControl::Recover => unreachable!(),
            };
            ensure!(client.execute(mutation, &[])? == count);
            let changed = read_values(true)?;
            ensure!(changed != pending_values);
            let refusal = config_repair::postgres_with_profile(&client, Some(profile))
                .expect_err("invalid captured Enum seed must refuse");
            ensure!(
                format!("{refusal:#}").contains("PostgreSQL initial record"),
                "unexpected refusal: {refusal:#}"
            );
            ensure!(
                client.with_session(read)? == before,
                "refusal changed retained service rows"
            );
            ensure!(
                relation_names()? == before_names && read_values(true)? == changed,
                "refusal changed pending relations or data"
            );
            println!(
                "captured Enum refusal retained both NG tables and all service/data rows ({} pending records)",
                changed.len()
            );
            return Ok(());
        }
        let repair = config_repair::postgres_with_profile(&client, Some(profile))?;
        ensure!(!repair.nothing_to_repair && repair.rolled_back_tables == pending.len());
        let mut expected = before.clone();
        expected.schema_storage[0].status = storage::STATUS_IDLE;
        expected.schema_storage[0].new_generation_created = storage::EMPTY_GENERATION.to_vec();
        ensure!(
            client.with_session(read)? == expected,
            "repair changed retained rows"
        );
        ensure!(
            relation_names()? == before_names.difference(&pending).cloned().collect(),
            "repair changed retained relations"
        );
        ensure!(config_repair::postgres_with_profile(&client, Some(profile))?.nothing_to_repair);
        ensure!(
            client.with_session(read)? == expected,
            "repeated repair changed retained rows"
        );
        let options = Options {
            bootstrap: Some(BootstrapOptions {
                profile,
                ..Default::default()
            }),
            recovery_root: scratch.clone(),
            rehearse: false,
        };
        let applied = postgres_apply::apply(&client, &options)?;
        ensure!(applied.executed && !applied.nothing_to_apply);
        require_preimages(
            applied
                .recovery_dir
                .as_deref()
                .context("missing committed preimages")?,
        )?;
        let output = client.with_session(read)?;
        ensure!(output.staged.is_empty() && !output.active.is_empty());
        output.validate()?;
        let output_values = read_values(false)?;
        ensure!(
            output_values
                .iter()
                .map(|(_, order)| *order)
                .collect::<Vec<_>>()
                == [0, 1, 2]
        );
        if !pending_values.is_empty() {
            ensure!(
                output_values == pending_values,
                "resumption changed generated enumeration values"
            );
        }
        let repeat = postgres_apply::apply(&client, &options)?;
        ensure!(repeat.nothing_to_apply && !repeat.executed && repeat.recovery_dir.is_none());
        ensure!(config_repair::postgres_with_profile(&client, Some(profile))?.nothing_to_repair);
        ensure!(
            client.with_session(read)? == output,
            "repeat changed recovered output"
        );
        println!(
            "captured Enum repair/resume: 2 exact NG relations removed; {expected_pending} pending records; {} retained stage parts; {} active parts; {} created tables",
            before.staged.len(),
            output.active.len(),
            applied.created_tables
        );
        Ok(())
    })();
    let size = admin.query_scalar(
        "SELECT pg_database_size($1)",
        &[SqlParam::Text(&fixture.database)],
    );
    if let Ok(Some(SqlValue::Int(bytes))) = size {
        println!(
            "owned repair clone {} before cleanup: {bytes} B",
            fixture.database
        );
    }
    drop(client);
    fixture.cleanup()?;
    result
}
