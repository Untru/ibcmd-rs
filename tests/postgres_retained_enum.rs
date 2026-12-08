//! Opt-in public CLI roundtrip on two disposable loopback databases.
use anyhow::{Context, Result, bail, ensure};
use ibcmd_config_apply::snapshot::{ConfigurationSnapshot, postgres::read};
use ibcmd_sql::sql::{
    SqlClient, SqlParam, SqlValue,
    postgres::{PgClient, PgTarget},
};
use std::{collections::BTreeMap, fs, path::Path, process::Command};
use uuid::Uuid;

use crate::common::{files, temp_dir};

#[path = "common/initial_enums.rs"]
mod initial_enums;

const OWNER: &str = "Enums/GeneratedValues.xml";
const PASSWORD_ENV: &str = "IBCMD_TEST_OWN_PG_ENUM_PASSWORD";

struct Database<'a> {
    admin: &'a PgClient,
    name: String,
    oid: Option<i64>,
}

impl Database<'_> {
    fn oid(&self) -> Result<Option<i64>> {
        match self.admin.query_scalar(
            "SELECT oid::bigint FROM pg_catalog.pg_database WHERE datname::text=$1",
            &[SqlParam::Text(&self.name)],
        )? {
            Some(SqlValue::Int(id)) => Ok(Some(id)),
            None => Ok(None),
            _ => bail!("ambiguous disposable PostgreSQL database identity"),
        }
    }

    fn cleanup(&mut self) -> Result<()> {
        let Some(actual) = self.oid()? else {
            return Ok(());
        };
        ensure!(
            self.oid == Some(actual),
            "disposable PostgreSQL identity changed"
        );
        let arguments = [SqlParam::I64(actual)];
        ensure!(
            matches!(
                self.admin.query_scalar(
                    "SELECT count(*) FROM pg_catalog.pg_stat_activity WHERE datid=$1::oid",
                    &arguments,
                )?,
                Some(SqlValue::Int(0))
            ),
            "disposable PostgreSQL database still has sessions"
        );
        let bytes = self
            .admin
            .query_scalar("SELECT pg_catalog.pg_database_size($1::oid)", &arguments)?;
        self.admin.with_session(|connection| {
            let tag = connection
                .query_with_tags(&format!("DROP DATABASE \"{}\"", self.name), &mut |_| {
                    bail!("unexpected DROP DATABASE payload")
                })?;
            ensure!(tag == ["DROP DATABASE"]);
            Ok(())
        })?;
        ensure!(
            self.oid()?.is_none(),
            "disposable PostgreSQL database remains"
        );
        println!(
            "Removed owned PostgreSQL database {} ({bytes:?} bytes)",
            self.name
        );
        self.oid = None;
        Ok(())
    }
}

impl Drop for Database<'_> {
    fn drop(&mut self) {
        if self.oid.is_some()
            && let Err(error) = self.cleanup()
        {
            eprintln!(
                "Owned PostgreSQL cleanup failed for {}: {error:#}",
                self.name
            );
        }
    }
}

struct Cli<'a> {
    target: &'a PgTarget,
    password: &'a str,
    root: &'a Path,
    profile: &'a str,
}

impl Cli<'_> {
    fn invoke(&self, args: &[&str], source: Option<&Path>) -> Result<()> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command.args(args);
        if let Some(source) = source {
            command.arg(source);
        }
        let endpoint = format!("{}:{}", self.target.host, self.target.port);
        command
            .args([
                format!("--db-server={endpoint}"),
                format!("--db-name={}", self.target.database),
                format!("--db-user={}", self.target.user),
                format!("--db-pwd-env={PASSWORD_ENV}"),
                format!("--settings={}", self.root.join("settings.json").display()),
            ])
            .current_dir(self.root)
            .env("PATH", "")
            .env("TEMP", self.root)
            .env("TMP", self.root);
        if args[0] == "infobase" {
            command.args([
                "--dbms=PostgreSQL".to_owned(),
                format!("--platform={}", self.profile),
                format!("--data={}", self.root.join("data").display()),
            ]);
        }
        for (name, _) in std::env::vars_os() {
            let upper = name.to_string_lossy().to_ascii_uppercase();
            if ["IBCMD_", "V8", "ONEC", "JAVA_", "JDK_", "EDT_", "PG"]
                .iter()
                .any(|prefix| upper.starts_with(prefix))
            {
                command.env_remove(name);
            }
        }
        command.env(PASSWORD_ENV, self.password);
        let output = command.output()?;
        if !output.status.success() {
            let diagnostic = String::from_utf8_lossy(&output.stderr)
                .replace(self.password, "<password>")
                .replace(&endpoint, "<loopback endpoint>");
            bail!("own {} failed: {diagnostic}", args.join(" "));
        }
        Ok(())
    }

    fn snapshot(&self) -> Result<ConfigurationSnapshot> {
        PgClient::new(self.target.clone()).with_session(read)
    }
}

fn write_source(root: &Path, source: BTreeMap<String, Vec<u8>>) -> Result<()> {
    for (relative, bytes) in source {
        let file = root.join(relative);
        fs::create_dir_all(file.parent().context("test file parent")?)?;
        fs::write(file, bytes)?;
    }
    Ok(())
}

fn source(root: &Path, modern: bool) -> Result<()> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
    let empty = fixtures.join(if modern {
        "empty-xml-8.5.1"
    } else {
        "empty-xml-8.3.27"
    });
    let mut configuration = fs::read(empty.join("Configuration.xml"))?;
    let mut generated = vec![(
        root.join("Configuration.xml"),
        std::sync::Arc::new(configuration.clone()),
    )];
    initial_enums::append(&fixtures, root, modern, &mut configuration, &mut generated);
    for (path, bytes) in generated {
        fs::create_dir_all(path.parent().context("generated source parent")?)?;
        fs::write(path, bytes.as_ref())?;
    }
    for (name, bytes) in files(&empty.join("Languages")) {
        let target = root.join("Languages").join(name);
        fs::create_dir_all(target.parent().context("language source parent")?)?;
        fs::write(target, bytes)?;
    }
    Ok(())
}

fn reordered(path: &Path) -> Result<Vec<u8>> {
    let xml = fs::read_to_string(path)?;
    let members = xml
        .match_indices("<EnumValue uuid=\"")
        .map(|(start, _)| {
            let end = xml[start..]
                .find("</EnumValue>")
                .context("value closing tag")?;
            Ok(start..start + end + "</EnumValue>".len())
        })
        .collect::<Result<Vec<_>>>()?;
    let [third, first, second] = members.as_slice() else {
        bail!("fixture must contain three retained values");
    };
    let gap = &xml[third.end..first.start];
    ensure!(gap == &xml[first.end..second.start]);
    Ok(format!(
        "{}{}{gap}{}{gap}{}{}",
        &xml[..third.start],
        &xml[first.clone()],
        &xml[second.clone()],
        &xml[third.clone()],
        &xml[second.end..]
    )
    .into_bytes())
}

#[test]
#[ignore = "requires the authorized local PostgreSQL fixture service"]
fn own_postgres_retained_enum_permutation_roundtrip() -> Result<()> {
    let server = std::env::var("IBCMD_RS_PG_TEST_SERVER")?;
    let user = std::env::var("IBCMD_RS_PG_TEST_USER")?;
    let password = std::env::var("IBCMD_RS_PG_TEST_PASSWORD")?;
    ensure!(
        !password.is_empty(),
        "test requires supplied PostgreSQL credentials"
    );
    let admin_target = PgTarget::new(&server, "postgres", Some(&user), Some(&password))?;
    ensure!(
        admin_target
            .host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        "test PostgreSQL must be a numeric loopback endpoint"
    );
    let admin = PgClient::new(admin_target.clone());
    for (profile, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let scratch = temp_dir("postgres-retained-enum");
        fs::create_dir(&*scratch)?;
        let scratch_path = scratch.to_path_buf();
        let name = format!("ibcmd_817_enum_{}", Uuid::new_v4().simple());
        let mut database = Database {
            admin: &admin,
            name: name.clone(),
            oid: None,
        };
        ensure!(database.oid()?.is_none(), "test database already exists");
        let target = PgTarget {
            database: name,
            ..admin_target.clone()
        };
        let cli = Cli {
            target: &target,
            password: &password,
            root: &scratch,
            profile,
        };
        let outcome = (|| -> Result<()> {
            fs::write(scratch.join("settings.json"), "{}")?;
            fs::create_dir(scratch.join("data"))?;
            let initial = scratch.join("input");
            source(&initial, modern)?;
            let created = cli.invoke(&["infobase", "create", "--create-database"], None);
            database.oid = database.oid()?;
            created?;
            ensure!(database.oid.is_some());
            let import = ["infobase", "config", "import"];
            let apply = [
                "infobase",
                "config",
                "apply",
                "--dynamic=disable",
                "--session-terminate=disable",
            ];
            cli.invoke(&import, Some(&initial))?;
            cli.invoke(&apply, None)?;
            let baseline = scratch.join("baseline");
            let export = ["infobase", "config", "export"];
            cli.invoke(&export, Some(&baseline))?;
            let mut expected = files(&baseline);
            expected.remove("ConfigDumpInfo.xml");
            expected.insert(OWNER.to_owned(), reordered(&baseline.join(OWNER))?);
            let next = scratch.join("changed");
            write_source(&next, expected.clone())?;
            cli.invoke(&import, Some(&next))?;
            let staged = cli.snapshot()?;
            ensure!(!staged.staged.is_empty());
            cli.invoke(&apply, None)?;
            let postimage = cli.snapshot()?;
            ensure!(postimage.staged.is_empty());
            ensure!(postimage.published_schema == staged.published_schema);
            let after = scratch.join("after");
            cli.invoke(&export, Some(&after))?;
            let mut actual = files(&after);
            actual.remove("ConfigDumpInfo.xml");
            ensure!(actual == expected, "retained source after apply differs");
            println!("Public PostgreSQL retained Enum permutation passed on {profile}");
            Ok(())
        })();
        let cleaned = database.cleanup();
        drop(scratch);
        ensure!(
            !scratch_path.exists(),
            "owned PostgreSQL test scratch remains"
        );
        cleaned?;
        outcome?;
    }
    Ok(())
}
