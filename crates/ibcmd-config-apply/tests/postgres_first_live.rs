//! Explicit opt-in: clone an own-created small, staged local fixture to one
//! uniquely named database; never modify the template. No platform process.
use anyhow::{Context, Result, ensure};
use ibcmd_config_apply::{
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
                for name in ["rows.pack", "manifest.json", "postimage.json"] {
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
        let repeat = postgres_apply::apply(&client, &options)?;
        ensure!(repeat.nothing_to_apply && !repeat.executed && repeat.recovery_dir.is_none());
        ensure!(client.with_session(read)?.fingerprint()? == output.fingerprint()?);
        Ok(())
    })();
    drop(client);
    fixture.cleanup()?;
    result
}
