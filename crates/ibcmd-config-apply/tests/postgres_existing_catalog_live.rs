//! Opt-in live proof using the exact small clean-room two-Catalog source
//! witnesses. The originals are never written; each run owns a fresh DB.
use anyhow::{Context, Result, bail, ensure};
use ibcmd_config_apply::snapshot::{ConfigurationSnapshot, postgres::read};
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    names::DbNames,
    postgres::Renderer,
    schema::{DbSchema, PhysicalTable, physical_tables},
    service_cache::{CACHE_ORDER, DB_NAMES, SI_VERSIONS},
};
use ibcmd_sql::sql::{
    SqlClient, SqlParam, SqlValue,
    postgres::{PgClient, PgTarget, query_on_with_tag},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use uuid::Uuid;

fn regular(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !meta.file_type().is_symlink() && (meta.is_file() || meta.is_dir())
}

fn directory(path: &Path) -> Result<()> {
    ensure!(path.is_absolute());
    for ancestor in path.ancestors() {
        let meta = fs::symlink_metadata(ancestor)?;
        ensure!(meta.is_dir() && regular(&meta), "linked fixture directory");
    }
    Ok(())
}

fn roster(root: &Path) -> Result<BTreeMap<PathBuf, [u8; 32]>> {
    fn walk(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, [u8; 32]>) -> Result<()> {
        let meta = fs::symlink_metadata(path)?;
        ensure!(regular(&meta), "unclassified test resource");
        if meta.is_dir() {
            for child in fs::read_dir(path)? {
                walk(root, &child?.path(), out)?;
            }
        } else {
            out.insert(
                path.strip_prefix(root)?.into(),
                Sha256::digest(fs::read(path)?).into(),
            );
        }
        Ok(())
    }
    directory(root)?;
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

fn require_witnesses(old: &Path, new: &Path, platform: &str) -> Result<()> {
    let parent = old.parent().context("missing canonical witness parent")?;
    ensure!(new.parent() == Some(parent));
    let bytes = fs::read(parent.join("manifest.json"))?;
    let expected = match platform {
        "8.3.27.2214" => "4953e70019e4719505487586d6328e5985f232c14f9b5607f673bab41e512a89",
        "8.5.1.1529" => "6be54abab932fbbf7354f8241371fc37840d9cf5f7326dca3ac9a85a3869dc16",
        _ => bail!("unmeasured witness profile"),
    };
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == expected,
        "wrong immutable witness manifest"
    );
    let manifest: Value = serde_json::from_slice(&bytes)?;
    ensure!(manifest["profile"] == platform);
    for (phase, path) in [("initial", old), ("B-first", new)] {
        let recorded = manifest["phases"]
            .as_array()
            .context("missing witness phases")?
            .iter()
            .find(|row| row["label"] == phase)
            .context("missing canonical witness phase")?["canonical_source_tree"]
            .as_object()
            .context("missing witness roster")?;
        let actual = roster(path)?;
        ensure!(actual.len() == 5 && recorded.len() == actual.len());
        for (name, hash) in recorded {
            let actual = actual
                .get(&PathBuf::from(
                    name.replace('/', std::path::MAIN_SEPARATOR_STR),
                ))
                .context("missing canonical witness file")?;
            let actual = actual
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            ensure!(hash == &actual, "canonical witness SHA differs");
        }
    }
    Ok(())
}

fn exact_command(client: &PgClient, statement: &str, tag: &str) -> Result<()> {
    client.with_session(|connection| {
        let tags = connection.query_with_tags(statement, &mut |_| bail!("unexpected SQL row"))?;
        ensure!(tags == [tag], "missing fixture SQL completion");
        Ok(())
    })
}

fn scalar(client: &PgClient, statement: &str, params: &[SqlParam<'_>]) -> Result<i64> {
    match client.query_scalar(statement, params)? {
        Some(SqlValue::Int(value)) => Ok(value),
        _ => bail!("missing fixture census"),
    }
}

struct Fixture<'a> {
    admin: &'a PgClient,
    database: String,
    scratch: PathBuf,
    oid: Option<i64>,
    cleaned: bool,
}

impl Fixture<'_> {
    fn current_oid(&self) -> Result<Option<i64>> {
        match self.admin.query_scalar(
            "SELECT oid::bigint FROM pg_catalog.pg_database WHERE datname::text=$1",
            &[SqlParam::Text(&self.database)],
        )? {
            Some(SqlValue::Int(oid)) => Ok(Some(oid)),
            None => Ok(None),
            _ => bail!("unexpected fixture database identity"),
        }
    }

    fn cleanup(&mut self) -> Result<()> {
        directory(&self.scratch)?;
        if let Some(actual) = self.current_oid()? {
            ensure!(
                self.oid.is_none_or(|oid| oid == actual),
                "owned database identity changed"
            );
            ensure!(
                scalar(
                    self.admin,
                    "SELECT count(*) FROM pg_catalog.pg_stat_activity WHERE datid=$1::oid",
                    &[SqlParam::I64(actual)]
                )? == 0,
                "owned database still has sessions"
            );
            let bytes = scalar(
                self.admin,
                "SELECT pg_catalog.pg_database_size($1::oid)",
                &[SqlParam::I64(actual)],
            )?;
            exact_command(
                self.admin,
                &format!("DROP DATABASE \"{}\"", self.database),
                "DROP DATABASE",
            )?;
            println!("removed owned PostgreSQL {} ({bytes} B)", self.database);
        }
        ensure!(self.current_oid()?.is_none(), "owned database remains");
        let files = roster(&self.scratch)?;
        let bytes = files.keys().try_fold(0u64, |sum, file| {
            Ok::<_, anyhow::Error>(sum + fs::metadata(self.scratch.join(file))?.len())
        })?;
        fs::remove_dir_all(&self.scratch)?;
        ensure!(!self.scratch.exists(), "owned fixture scratch remains");
        println!(
            "removed owned scratch {} ({bytes} B)",
            self.scratch.display()
        );
        self.cleaned = true;
        Ok(())
    }
}
impl Drop for Fixture<'_> {
    fn drop(&mut self) {
        if !self.cleaned
            && let Err(err) = self.cleanup()
        {
            eprintln!("fixture cleanup failed: {err:#}");
        }
    }
}

struct Runner<'a> {
    exe: &'a Path,
    target: &'a PgTarget,
    platform: &'a str,
    password: &'a str,
}

impl Runner<'_> {
    fn cli(&self, fixture: &Fixture<'_>, operation: &[&str], source: Option<&Path>) -> Result<()> {
        let mut cmd = Command::new(self.exe);
        cmd.args(operation)
            .arg("--dbms=PostgreSQL")
            .arg(format!(
                "--db-server={}:{}",
                self.target.host, self.target.port
            ))
            .arg(format!("--db-user={}", self.target.user))
            .arg("--db-pwd-env=IBCMD_RS_PG_CATALOG_PWD")
            .arg(format!("--db-name={}", fixture.database))
            .arg(format!("--platform={}", self.platform))
            .arg(format!(
                "--settings={}",
                fixture.scratch.join("settings.json").display()
            ))
            .arg(format!("--data={}", fixture.scratch.join("data").display()))
            .current_dir(&fixture.scratch)
            .env("TEMP", &fixture.scratch)
            .env("TMP", &fixture.scratch)
            .env("PATH", "");
        for (name, _) in std::env::vars_os() {
            let upper = name.to_string_lossy().to_ascii_uppercase();
            if ["IBCMD_", "V8", "ONEC", "JAVA_", "JDK_", "EDT_", "PG"]
                .iter()
                .any(|prefix| upper.starts_with(prefix))
            {
                cmd.env_remove(name);
            }
        }
        cmd.env("IBCMD_RS_PG_CATALOG_PWD", self.password);
        if let Some(source) = source {
            cmd.arg(source);
        }
        let output = cmd.output()?;
        println!(
            "own {}: {} (stdout {} B, stderr {} B)",
            operation.join(" "),
            output.status,
            output.stdout.len(),
            output.stderr.len()
        );
        ensure!(
            output.status.success(),
            "own {}: {}",
            operation.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }
}

fn names(snapshot: &ConfigurationSnapshot) -> Result<DbNames> {
    let mut parts = snapshot
        .params
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(DB_NAMES))
        .collect::<Vec<_>>();
    parts.sort_by_key(|row| row.part);
    let mut bytes = Vec::new();
    for (part, row) in parts.into_iter().enumerate() {
        ensure!(usize::try_from(row.part)? == part);
        bytes.extend(&row.bytes);
    }
    DbNames::parse_strict(&inflate_complete_row(&bytes)?)
}

fn catalog_uuids(old: &Path, new: &Path) -> Result<(String, String, String)> {
    let descriptor = |path: &Path, name: &str| {
        MetadataXml::parse(&fs::read(
            path.join("Catalogs").join(format!("{name}.xml")),
        )?)
    };
    let a = descriptor(old, "AAFirst")?;
    let b = descriptor(old, "ZZSecond")?;
    let b_new = descriptor(new, "ZZSecond")?;
    let a = a.object()?;
    let b = b.object()?;
    let b_new = b_new.object()?;
    ensure!(a.name == "Catalog" && b.name == "Catalog" && b_new.name == "Catalog");
    let id = |object: &ibcmd_metadata_model::metadata_model::xml::Element| -> Result<String> {
        Ok(Uuid::parse_str(object.attr("uuid").context("catalog UUID")?)?.to_string())
    };
    ensure!(id(b)? == id(b_new)?);
    ensure!(
        b.child("ChildObjects")
            .is_none_or(|node| node.children.is_empty())
    );
    let [added] = b_new
        .child("ChildObjects")
        .context("new Catalog members")?
        .children
        .as_slice()
    else {
        bail!("expected exactly one added attribute")
    };
    ensure!(added.name == "Attribute");
    Ok((id(a)?, id(b)?, id(added)?))
}

fn only_model(snapshot: &ConfigurationSnapshot, number: u64) -> Result<PhysicalTable> {
    let schema = DbSchema::parse_strict(&snapshot.published_schema)?;
    let mut tables = physical_tables(&schema.named(&format!("Reference{number}"))?)?;
    ensure!(tables.len() == 1, "unexpected Catalog companion table");
    Ok(tables.remove(0))
}

fn seed(client: &PgClient, table: &PhysicalTable) -> Result<()> {
    let renderer = Renderer::new(63)?;
    let table_sql = format!("public.{}", renderer.identifier(&table.name)?);
    let fields = table
        .columns
        .iter()
        .map(|col| col.name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    ensure!(
        fields
            == [
                "_idrref",
                "_version",
                "_marked",
                "_predefinedid",
                "_code",
                "_description"
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        "expected the exact ordinary clean-room Catalog model"
    );
    ensure!(scalar(client, &format!("SELECT count(*) FROM {table_sql}"), &[])? == 0);
    let ty = |name: &str| {
        renderer.column_type(
            table
                .columns
                .iter()
                .find(|col| col.name.eq_ignore_ascii_case(name))
                .context("missing typed fixture column")?,
        )
    };
    let sql = format!(
        "INSERT INTO {table_sql}(_idrref,_version,_marked,_predefinedid,_code,_description) VALUES($1,$2,false,$3,$4::{},$5::{})",
        ty("_Code")?,
        ty("_Description")?
    );
    client.with_session(|connection| {
        let zero = [0u8; 16];
        for (number, version, description) in [(1u8, 0, "Alpha Рус 😀"), (2, 17, "Beta")] {
            let mut id = [0u8; 16];
            id[15] = number;
            let code = number.to_string();
            let (_, tag) = query_on_with_tag(
                connection,
                &sql,
                &[
                    SqlParam::Binary(&id),
                    SqlParam::I32(version),
                    SqlParam::Binary(&zero),
                    SqlParam::Text(&code),
                    SqlParam::Text(description),
                ],
                &mut |_| bail!("unexpected fixture INSERT result"),
            )?;
            ensure!(tag.as_deref() == Some("INSERT 0 1"));
        }
        Ok(())
    })
}

#[derive(Debug, PartialEq, Eq)]
struct Receipt {
    relation: Value,
    rows: Vec<Value>,
}

fn receipt(client: &PgClient, model: &PhysicalTable) -> Result<Receipt> {
    let table = format!("public.{}", Renderer::new(63)?.identifier(&model.name)?);
    let relation = client.query_scalar("SELECT json_build_object('oid',c.oid::bigint,'filenode',pg_relation_filenode(c.oid)::bigint,'rowtype',c.reltype::bigint,'arraytype',t.typarray::bigint,'indexes',(SELECT json_agg(json_build_object('oid',ic.oid::bigint,'type',ic.reltype::bigint,'name',ic.relname,'definition',pg_get_indexdef(ic.oid)) ORDER BY ic.relname) FROM pg_index i JOIN pg_class ic ON ic.oid=i.indexrelid WHERE i.indrelid=c.oid),'columns',(SELECT json_agg(json_build_object('name',a.attname,'type',format_type(a.atttypid,a.atttypmod),'notnull',a.attnotnull) ORDER BY a.attnum) FROM pg_attribute a WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped))::text FROM pg_class c JOIN pg_type t ON t.oid=c.reltype WHERE c.oid=to_regclass($1)", &[SqlParam::Text(&table)])?;
    let Some(SqlValue::Text(relation)) = relation else {
        bail!("missing live Catalog relation identity")
    };
    let rows = client.query_rows(&format!("SELECT json_build_object('xmin',t.xmin::text,'ctid',t.ctid::text,'values',row_to_json(t))::text FROM {table} t ORDER BY _idrref"), &[])?;
    Ok(Receipt {
        relation: serde_json::from_str(&relation)?,
        rows: rows
            .iter()
            .map(|r| Ok(serde_json::from_str(r.text(0)?)?))
            .collect::<Result<_>>()?,
    })
}

fn verify_rebuilt(before: &Receipt, after: &Receipt, added: &str) -> Result<()> {
    for key in ["oid", "filenode", "rowtype", "arraytype"] {
        ensure!(
            before.relation[key].is_number() && before.relation[key] != after.relation[key],
            "Catalog {key} did not renew"
        );
    }
    let old_indexes = before.relation["indexes"]
        .as_array()
        .context("old indexes")?;
    let new_indexes = after.relation["indexes"]
        .as_array()
        .context("new indexes")?;
    ensure!(!old_indexes.is_empty() && old_indexes.len() == new_indexes.len());
    for (old, new) in old_indexes.iter().zip(new_indexes) {
        ensure!(
            old["name"] == new["name"]
                && old["definition"] == new["definition"]
                && old["oid"] != new["oid"],
            "index definition or generation differs"
        );
        if old["type"].as_i64().is_some_and(|oid| oid != 0) {
            ensure!(old["type"] != new["type"]);
        }
    }
    ensure!(before.rows.len() == 2 && after.rows.len() == 2);
    for (old, new) in before.rows.iter().zip(&after.rows) {
        ensure!(old["xmin"] != new["xmin"] && new["values"]["_version"] == 0);
        let mut old_values = old["values"].as_object().context("old row cells")?.clone();
        let mut new_values = new["values"].as_object().context("new row cells")?.clone();
        old_values.remove("_version");
        new_values.remove("_version");
        ensure!(
            new_values.remove(added) == Some(Value::String(String::new()))
                && old_values == new_values,
            "Catalog copy changed an ordinary cell or default"
        );
    }
    let old_columns = before.relation["columns"]
        .as_array()
        .context("old columns")?;
    let new_columns = after.relation["columns"]
        .as_array()
        .context("new columns")?;
    ensure!(
        new_columns.len() == old_columns.len() + 1
            && new_columns
                .iter()
                .filter(|c| c["name"] != added)
                .eq(old_columns.iter())
    );
    Ok(())
}

#[test]
#[ignore = "requires own exact CLI and compact clean-room source witnesses, disposable numeric loopback PostgreSQL"]
fn populated_catalog_addition_preserves_cells_and_repeat() -> Result<()> {
    let (platform, modern) = match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
        "83" => ("8.3.27.2214", false),
        "85" => ("8.5.1.1529", true),
        _ => bail!("exact measured profile required"),
    };
    let exe = PathBuf::from(std::env::var("IBCMD_RS_PG_TEST_EXE")?);
    let old = PathBuf::from(std::env::var("IBCMD_RS_PG_TEST_INITIAL")?);
    let new = PathBuf::from(std::env::var("IBCMD_RS_PG_TEST_ADDITION")?);
    ensure!(exe.is_absolute() && fs::symlink_metadata(&exe)?.is_file());
    let sha = format!("{:x}", Sha256::digest(fs::read(&exe)?));
    ensure!(sha.eq_ignore_ascii_case(&std::env::var("IBCMD_RS_PG_TEST_EXE_SHA256")?));
    let version = Command::new(&exe)
        .arg("--version")
        .env("PATH", "")
        .output()?;
    ensure!(
        version.status.success()
            && String::from_utf8_lossy(&version.stdout).starts_with("ibcmd-rs ")
    );
    let old_roster = roster(&old)?;
    let new_roster = roster(&new)?;
    ensure!(old_roster.len() == 5 && new_roster.len() == 5);
    require_witnesses(&old, &new, platform)?;
    let (unrelated_uuid, affected_uuid, added_uuid) = catalog_uuids(&old, &new)?;
    let server = std::env::var("IBCMD_RS_PG_TEST_SERVER")?;
    let user = std::env::var("IBCMD_RS_PG_TEST_USER")?;
    let password = std::env::var("IBCMD_RS_PG_TEST_PASSWORD")?;
    let target = PgTarget::new(&server, "postgres", Some(&user), Some(&password))?;
    ensure!(
        target
            .host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
    );
    let admin = PgClient::new(target.clone());
    let database = format!("ibcmd_817_catalog_{}", Uuid::new_v4().simple());
    let scratch = std::env::temp_dir().join(&database);
    directory(scratch.parent().context("owned scratch parent")?)?;
    ensure!(
        !scratch.exists()
            && scalar(
                &admin,
                "SELECT count(*) FROM pg_database WHERE datname::text=$1",
                &[SqlParam::Text(&database)]
            )? == 0
    );
    fs::create_dir(&scratch)?;
    let mut fixture = Fixture {
        admin: &admin,
        database: database.clone(),
        scratch,
        oid: None,
        cleaned: false,
    };
    let runner = Runner {
        exe: &exe,
        target: &target,
        platform,
        password: &password,
    };
    let result = (|| -> Result<()> {
        fs::write(fixture.scratch.join("settings.json"), "{}")?;
        fs::create_dir(fixture.scratch.join("data"))?;
        runner.cli(&fixture, &["infobase", "create", "--create-database"], None)?;
        fixture.oid = fixture.current_oid()?;
        ensure!(fixture.oid.is_some());
        runner.cli(&fixture, &["infobase", "config", "import"], Some(&old))?;
        let apply = [
            "infobase",
            "config",
            "apply",
            "--dynamic=disable",
            "--session-terminate=disable",
        ];
        runner.cli(&fixture, &apply, None)?;
        let client = PgClient::new(PgTarget {
            database,
            ..target.clone()
        });
        let initial = client.with_session(read)?;
        let before_names = names(&initial)?;
        let affected_number = before_names
            .number_of(&affected_uuid, "Reference")
            .context("affected Catalog DBNames")?;
        let unrelated_number = before_names
            .number_of(&unrelated_uuid, "Reference")
            .context("unrelated Catalog DBNames")?;
        ensure!(affected_number != unrelated_number);
        let affected = only_model(&initial, affected_number)?;
        let unrelated = only_model(&initial, unrelated_number)?;
        seed(&client, &affected)?;
        seed(&client, &unrelated)?;
        let affected_before = receipt(&client, &affected)?;
        let unrelated_before = receipt(&client, &unrelated)?;
        runner.cli(&fixture, &["infobase", "config", "import"], Some(&new))?;
        let before = client.with_session(read)?;
        ensure!(!before.staged.is_empty() && before.active == initial.active);
        if let Err(error) = runner.cli(&fixture, &apply, None) {
            ensure!(
                client.with_session(read)? == before
                    && receipt(&client, &affected)? == affected_before
                    && receipt(&client, &unrelated)? == unrelated_before,
                "failure changed source generation"
            );
            return Err(error);
        }
        let after = client.with_session(read)?;
        ensure!(
            after.staged.is_empty()
                && after.active != before.active
                && after.published_schema != before.published_schema
        );
        let after_names = names(&after)?;
        let added_number = after_names
            .number_of(&added_uuid, "Fld")
            .context("added field name")?;
        let occupied = before_names
            .entries
            .iter()
            .map(|e| e.number)
            .collect::<BTreeSet<_>>();
        let expected = if modern {
            (affected_number..=before_names.max)
                .find(|n| !occupied.contains(n))
                .unwrap_or(before_names.max + 1)
        } else {
            before_names.max + 1
        };
        ensure!(
            added_number == expected,
            "wrong exact-build DBNames allocation"
        );
        ensure!(
            before_names
                .entries
                .iter()
                .all(|entry| after_names.entries.contains(entry))
        );
        let new_model = only_model(&after, affected_number)?;
        let rebuilt = receipt(&client, &new_model)?;
        verify_rebuilt(&affected_before, &rebuilt, &format!("_fld{added_number}"))?;
        ensure!(receipt(&client, &unrelated)? == unrelated_before);
        for name in CACHE_ORDER.iter().copied().chain([SI_VERSIONS]) {
            let old = before
                .params
                .iter()
                .filter(|r| r.name.eq_ignore_ascii_case(name))
                .collect::<Vec<_>>();
            let new = after
                .params
                .iter()
                .filter(|r| r.name.eq_ignore_ascii_case(name))
                .collect::<Vec<_>>();
            ensure!(
                !old.is_empty() && !new.is_empty(),
                "missing SI service {name}"
            );
        }
        let recovery = roster(&fixture.scratch.join("data").join("config-apply-recovery"))?;
        runner.cli(&fixture, &apply, None)?;
        ensure!(
            client.with_session(read)? == after
                && receipt(&client, &new_model)? == rebuilt
                && receipt(&client, &unrelated)? == unrelated_before,
            "repeat changed committed data or schema"
        );
        ensure!(
            roster(&fixture.scratch.join("data").join("config-apply-recovery"))? == recovery,
            "repeat changed recovery artifacts"
        );
        println!(
            "{platform}: two affected and two unrelated retained records; added field {added_number}, prior max {}; exact relation/row/index proof",
            before_names.max
        );
        Ok(())
    })();
    fixture.cleanup()?;
    require_witnesses(&old, &new, platform)?;
    ensure!(
        roster(&old)? == old_roster
            && roster(&new)? == new_roster
            && format!("{:x}", Sha256::digest(fs::read(&exe)?)) == sha,
        "immutable fixture or executable changed"
    );
    result
}
