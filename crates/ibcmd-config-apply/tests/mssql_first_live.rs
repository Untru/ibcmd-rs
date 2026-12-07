//! Opt-in local SQL Server acceptance of rollback and subsequent own recovery.
//! The only fault injection is in this test's freshly rendered transaction.
#![cfg(windows)]

use anyhow::{Context, Result, bail, ensure};
use ibcmd_config_apply::{
    config_repair,
    mssql_config_apply::{
        ConfigApplyOptions,
        model::{quote_ident, quote_string},
        plan,
    },
    snapshot::{ConfigurationSnapshot, mssql::read},
};
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_mssql_live::{
    mssql_main_activation::{MainActivationRowSource, MainStorageRow},
    mssql_platform_profile::{MssqlNativePlatformProfile, session_visibility_gate},
};
use ibcmd_restructure::{
    initial::reference_storage_bytes,
    schema::{DbSchema, PhysicalTable, TableView, enum_main_entry, physical_tables},
};
use ibcmd_sql::sql::{
    ScriptVariables, SqlClient, SqlExec, SqlLogin, SqlParam, SqlRow, SqlTarget, SqlValue,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
};
use uuid::Uuid;

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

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
        bail!("ordinary first publication must not read existing activation")
    }
}

fn local_sql() -> Result<SqlExec> {
    // This explicitly opted-in test uses integrated authentication only on
    // localhost, with the lab's self-signed SQL Server certificate.
    SqlExec::sql_server(SqlTarget {
        server: "localhost".into(),
        database: Some("master".into()),
        login: SqlLogin::Integrated,
        trust_server_certificate: true,
    })
}

fn database_id(client: &dyn SqlClient, name: &str) -> Result<Option<SqlValue>> {
    client.query_scalar(
        "SELECT CONVERT(bigint, DB_ID(@P1))",
        &[SqlParam::Text(name)],
    )
}

fn require_unlinked_directory(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "expected an absolute owned directory");
    for directory in path.ancestors() {
        let meta = fs::symlink_metadata(directory)?;
        ensure!(
            meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "unexpected linked or non-directory scratch ancestor: {}",
            directory.display()
        );
    }
    Ok(())
}

fn remove_owned_tree(root: &Path) -> Result<u64> {
    // No recursive deletion across a junction, symlink or unknown special
    // entry. Called only for the exact freshly created, unique test root.
    let meta = fs::symlink_metadata(root)?;
    ensure!(
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "unexpected reparse point"
    );
    if meta.is_file() {
        let size = meta.len();
        fs::remove_file(root)?;
        return Ok(size);
    }
    ensure!(meta.is_dir(), "unexpected scratch entry");
    let mut bytes = 0;
    for entry in fs::read_dir(root)? {
        bytes += remove_owned_tree(&entry?.path())?;
    }
    fs::remove_dir(root)?;
    Ok(bytes)
}

struct Fixture<'a> {
    admin: &'a dyn SqlClient,
    database: String,
    scratch: PathBuf,
    cleaned: bool,
}

impl Fixture<'_> {
    fn paths(&self) -> [PathBuf; 2] {
        [self.scratch.join("data.mdf"), self.scratch.join("log.ldf")]
    }

    fn provision(&self) -> Result<()> {
        require_unlinked_directory(&self.scratch)?;
        let [data, log] = self.paths();
        ensure!(
            [&data, &log].into_iter().all(|path| matches!(fs::symlink_metadata(path), Err(error) if error.kind()==std::io::ErrorKind::NotFound)),
            "fixture database file already exists"
        );
        let path = |file: &Path| quote_string(&file.display().to_string());
        self.admin.execute(
            &format!(
                "CREATE DATABASE {} ON (NAME=N'owned_data',FILENAME=N'{}') LOG ON (NAME=N'owned_log',FILENAME=N'{}') COLLATE Cyrillic_General_CI_AS",
                quote_ident(&self.database)?, path(&data), path(&log)
            ),
            &[],
        )?;
        Ok(())
    }

    fn cleanup(&mut self) -> Result<()> {
        require_unlinked_directory(&self.scratch)?;
        if matches!(
            database_id(self.admin, &self.database)?,
            Some(SqlValue::Int(_))
        ) {
            let files = self.admin.query_rows(
                "SELECT physical_name,CONVERT(bigint,size)*8192 FROM sys.master_files WHERE database_id=DB_ID(@P1)",
                &[SqlParam::Text(&self.database)],
            )?;
            let paths = files
                .iter()
                .map(|row| Ok(PathBuf::from(row.text(0)?)))
                .collect::<Result<BTreeSet<_>>>()?;
            ensure!(
                paths == self.paths().into_iter().collect(),
                "refusing unexpected database file ownership"
            );
            for path in self.paths() {
                let meta = fs::symlink_metadata(path)?;
                ensure!(
                    meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                    "refusing linked or non-regular database file"
                );
            }
            ensure!(
                self.admin.query_scalar(
                    &format!("{}SELECT COUNT_BIG(*) FROM sys.dm_exec_sessions WHERE database_id=DB_ID(@P1) AND is_user_process=1",session_visibility_gate(57989)),
                    &[SqlParam::Text(&self.database)]
                )? == Some(SqlValue::Int(0)),
                "owned database still has active sessions"
            );
            let bytes: i64 = files
                .iter()
                .map(|row| row.i64(1))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .sum();
            println!(
                "owned MSSQL fixture {}: {bytes} B allocated before cleanup",
                self.database
            );
            self.admin.execute(
                &format!("DROP DATABASE {}", quote_ident(&self.database)?),
                &[],
            )?;
        }
        ensure!(
            !matches!(
                database_id(self.admin, &self.database)?,
                Some(SqlValue::Int(_))
            ),
            "owned database remains"
        );
        ensure!(
            self.paths().iter().all(|path| !path.exists()),
            "owned SQL database files remain"
        );
        let bytes = remove_owned_tree(&self.scratch)?;
        ensure!(!self.scratch.exists(), "owned scratch remains");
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
            && let Err(error) = self.cleanup()
        {
            eprintln!(
                "owned MSSQL fixture {} cleanup failed: {error:#}",
                self.database
            );
        }
    }
}

fn cli(
    exe: &Path,
    fixture: &Fixture<'_>,
    platform: &str,
    operation: &[&str],
    source: Option<&Path>,
) -> Result<()> {
    let mut cmd = Command::new(exe);
    cmd.args(operation)
        .args([
            "--dbms=MSSQLServer",
            "--db-server=localhost",
            "--trust-server-certificate",
        ])
        .arg(format!("--db-name={}", fixture.database))
        .arg(format!("--platform={platform}"))
        .arg(format!(
            "--settings={}",
            fixture.scratch.join("settings.json").display()
        ))
        .arg(format!(
            "--data={}",
            fixture.scratch.join("cli-data").display()
        ))
        .current_dir(&fixture.scratch)
        .env("TEMP", &fixture.scratch)
        .env("TMP", &fixture.scratch)
        .env("PATH", "");
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if ["IBCMD_", "V8", "ONEC", "JAVA_", "JDK_", "EDT_"]
            .iter()
            .any(|prefix| upper.starts_with(prefix))
        {
            cmd.env_remove(name);
        }
    }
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

/// Require a small, ordinary clean-room XML configuration with just a
/// language and an empty/populated Enum. The expected generated values
/// come from its actual descriptor, not from the candidate SQL output.
fn expected_values(source: &Path) -> Result<Vec<(Vec<u8>, i64)>> {
    let mut found = fs::read_dir(source)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<BTreeSet<_>>>()?;
    for name in ["Configuration.xml", "ConfigDumpInfo.xml"] {
        if found.contains(name) {
            let meta = fs::symlink_metadata(source.join(name))?;
            ensure!(meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0);
        }
    }
    found.remove("ConfigDumpInfo.xml");
    ensure!(
        found
            == [
                "Configuration.xml".to_owned(),
                "Enums".to_owned(),
                "Languages".to_owned()
            ]
            .into_iter()
            .collect(),
        "expected only an ordinary compact fixture tree"
    );
    for (name, count) in [("Enums", 2), ("Languages", 1)] {
        let dir = source.join(name);
        let meta = fs::symlink_metadata(&dir)?;
        ensure!(meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0);
        let children = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        ensure!(
            children.len() == count
                && children
                    .iter()
                    .all(|entry| fs::symlink_metadata(entry.path())
                        .is_ok_and(|meta| meta.is_file()
                            && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
                        && entry.path().extension().is_some_and(|ext| ext == "xml"))
        );
    }
    let root = MetadataXml::parse(&fs::read(source.join("Configuration.xml"))?)?;
    let children = &root
        .object()?
        .child("ChildObjects")
        .context("configuration child objects")?
        .children;
    ensure!(
        children.len() == 3
            && children.iter().filter(|child| child.name == "Enum").count() == 2
            && children
                .iter()
                .filter(|child| child.name == "Language")
                .count()
                == 1,
        "expected only two Enums and a language"
    );
    let mut groups = Vec::new();
    for child in children.iter().filter(|child| child.name == "Enum") {
        ensure!(
            child
                .text
                .chars()
                .all(|ch| ch.is_alphanumeric() || ch == '_'),
            "unexpected fixture Enum name"
        );
        let xml = MetadataXml::parse(&fs::read(
            source.join("Enums").join(format!("{}.xml", child.text)),
        )?)?;
        let object = xml.object()?;
        ensure!(object.name == "Enum", "expected Enum descriptor");
        let mut values = Vec::new();
        if let Some(list) = object.child("ChildObjects") {
            for (ordinal, value) in list.children.iter().enumerate() {
                ensure!(value.name == "EnumValue", "unexpected Enum child");
                let id = Uuid::parse_str(value.attr("uuid").context("Enum value UUID")?)?;
                values.push((
                    reference_storage_bytes(id.as_bytes()).to_vec(),
                    i64::try_from(ordinal)?,
                ));
            }
        }
        groups.push(values);
    }
    groups.sort_by_key(Vec::len);
    ensure!(
        groups[0].is_empty() && groups[1].len() == 3,
        "expected empty and three-value Enums"
    );
    Ok(groups.pop().unwrap())
}

fn catalog(client: &dyn SqlClient, database: &str) -> Result<BTreeMap<String, (i64, i64)>> {
    let db = quote_ident(database)?;
    let rows = client.query_rows(
        &format!("SELECT t.name,CONVERT(bigint,t.object_id) FROM {db}.sys.tables t JOIN {db}.sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' ORDER BY t.name"),
        &[],
    )?;
    rows.iter()
        .map(|row| {
            let name = row.text(0)?;
            let Some(SqlValue::Int(count)) = client.query_scalar(
                &format!(
                    "SELECT COUNT_BIG(*) FROM {db}.dbo.{} OPTION (EXPAND VIEWS)",
                    quote_ident(name)?
                ),
                &[],
            )?
            else {
                bail!("missing table count")
            };
            Ok((name.to_owned(), (row.i64(1)?, count)))
        })
        .collect()
}

fn catalog_shape(client: &dyn SqlClient, database: &str) -> Result<(Vec<SqlRow>, Vec<SqlRow>)> {
    let db = quote_ident(database)?;
    let columns=client.query_rows(&format!("SELECT t.name,c.name,c.column_id,c.system_type_id,c.max_length,c.precision,c.scale,c.is_nullable,c.is_identity FROM {db}.sys.columns c JOIN {db}.sys.tables t ON t.object_id=c.object_id JOIN {db}.sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' ORDER BY t.name,c.column_id"),&[])?;
    let indexes=client.query_rows(&format!("SELECT t.name,i.name,i.index_id,i.type,i.is_primary_key,i.is_unique,k.key_ordinal,k.index_column_id,c.name,k.is_descending_key,k.is_included_column FROM {db}.sys.indexes i JOIN {db}.sys.tables t ON t.object_id=i.object_id JOIN {db}.sys.schemas s ON s.schema_id=t.schema_id JOIN {db}.sys.index_columns k ON k.object_id=i.object_id AND k.index_id=i.index_id JOIN {db}.sys.columns c ON c.object_id=k.object_id AND c.column_id=k.column_id WHERE s.name=N'dbo' ORDER BY t.name,i.index_id,k.index_column_id"),&[])?;
    Ok((columns, indexes))
}

fn assert_same(
    client: &dyn SqlClient,
    database: &str,
    before: &ConfigurationSnapshot,
    tables: &BTreeMap<String, (i64, i64)>,
    shape: &(Vec<SqlRow>, Vec<SqlRow>),
) -> Result<()> {
    ensure!(
        read(client, database)? == *before,
        "configuration snapshot changed after rollback/repair"
    );
    ensure!(
        catalog(client, database)? == *tables,
        "physical table identities or row census changed after rollback/repair"
    );
    ensure!(
        catalog_shape(client, database)? == *shape,
        "physical column or index definition changed after rollback/repair"
    );
    Ok(())
}

fn enum_rows(client: &dyn SqlClient, database: &str, table: &str) -> Result<Vec<(Vec<u8>, i64)>> {
    let rows = client.query_rows(
        &format!(
            "SELECT _IDRRef,CONVERT(bigint,_EnumOrder) FROM {}.dbo.{} ORDER BY _EnumOrder",
            quote_ident(database)?,
            quote_ident(table)?
        ),
        &[],
    )?;
    rows.iter()
        .map(|row| Ok((row.binary(0)?.to_vec(), row.i64(1)?)))
        .collect()
}

fn require_recovery_artifact(
    fixture: &Fixture<'_>,
) -> Result<(PathBuf, BTreeMap<String, [u8; 32]>)> {
    let root = fixture
        .scratch
        .join("ibcmd-rs")
        .join("config-apply-recovery");
    require_unlinked_directory(&root)?;
    let entries = fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
    ensure!(
        entries.len() == 1,
        "expected one committed recovery artifact"
    );
    let artifact = entries[0].path();
    let meta = fs::symlink_metadata(&artifact)?;
    ensure!(
        meta.is_dir()
            && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && entries[0]
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("{}-", fixture.database))
    );
    let mut roster = BTreeMap::<String, [u8; 32]>::new();
    let mut manifest = None;
    for entry in fs::read_dir(&artifact)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("non-UTF8 recovery file name"))?;
        let meta = fs::symlink_metadata(entry.path())?;
        ensure!(
            meta.is_file()
                && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                && meta.len() > 0,
            "unclassified recovery file"
        );
        let bytes = fs::read(entry.path())?;
        ensure!(
            bytes.len() as u64 == meta.len(),
            "recovery file size changed"
        );
        ensure!(
            roster
                .insert(name.clone(), Sha256::digest(&bytes).into())
                .is_none(),
            "duplicate recovery file"
        );
        if name == "manifest.json" {
            manifest = Some(serde_json::from_slice::<serde_json::Value>(&bytes)?);
        }
    }
    ensure!(
        roster.keys().map(String::as_str).eq([
            "README.txt",
            "changed-preimages.json",
            "manifest.json"
        ]),
        "unexpected committed recovery file roster"
    );
    let manifest = manifest.context("missing recovery manifest")?;
    let expected = manifest["preimages_sha256"]
        .as_str()
        .context("missing recovery preimages hash")?;
    let actual = roster["changed-preimages.json"]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    ensure!(
        actual.eq_ignore_ascii_case(expected)
            && manifest["database"] == fixture.database
            && manifest["kind"] == "sqlserver_first_publication_preimage"
            && manifest["includes_preimage_bytes"] == true
            && manifest["rehearsal"] == false,
        "recovery manifest does not bind exact committed preimages"
    );
    Ok((artifact, roster))
}

fn verify_enum_indexes(
    client: &dyn SqlClient,
    database: &str,
    table: &PhysicalTable,
) -> Result<()> {
    let db = quote_ident(database)?;
    let rows=client.query_rows(
        &format!("SELECT CASE WHEN i.is_primary_key=1 THEN N'' ELSE i.name END,CONVERT(bigint,i.is_unique),CONVERT(bigint,i.type),c.name,CONVERT(bigint,k.is_descending_key),CONVERT(bigint,k.is_included_column) FROM {db}.sys.indexes i JOIN {db}.sys.tables t ON t.object_id=i.object_id JOIN {db}.sys.index_columns k ON k.object_id=i.object_id AND k.index_id=i.index_id JOIN {db}.sys.columns c ON c.object_id=k.object_id AND c.column_id=k.column_id WHERE t.name=@P1 ORDER BY i.index_id,k.index_column_id"),
        &[SqlParam::Text(&table.name)]
    )?;
    let mut actual = BTreeMap::<String, (bool, bool, Vec<String>)>::new();
    for row in rows {
        ensure!(row.i64(4)? == 0 && row.i64(5)? == 0 && matches!(row.i64(2)?, 1 | 2));
        let entry = actual.entry(row.text(0)?.to_owned()).or_insert((
            row.i64(1)? == 1,
            row.i64(2)? == 1,
            Vec::new(),
        ));
        entry.2.push(row.text(3)?.to_owned());
    }
    let mut expected: BTreeMap<_, _> = table
        .indexes
        .iter()
        .map(|index| {
            (
                index.name.clone(),
                (index.unique, index.clustered, index.columns.clone()),
            )
        })
        .collect();
    let primary = table
        .inline_pk
        .clone()
        .context("expected ordinary inline primary key")?;
    expected.insert(String::new(), (true, true, vec![primary]));
    ensure!(
        actual == expected,
        "actual Enum key layout differs from the typed schema"
    );
    Ok(())
}

fn verify_final(
    client: &dyn SqlClient,
    database: &str,
    before: &BTreeMap<String, (i64, i64)>,
    output: &ConfigurationSnapshot,
    expected: Vec<(Vec<u8>, i64)>,
) -> Result<()> {
    let schema = DbSchema::parse_strict(&output.published_schema)?;
    let mut names = BTreeSet::new();
    let mut values = Vec::new();
    for position in 0..schema.len() {
        let model = schema.view(position)?;
        if let Ok(enumeration) = enum_main_entry(model.number()?)
            && model.same_definition_except_number(&TableView::new(&enumeration)?)
        {
            for table in physical_tables(&model)? {
                ensure!(
                    names.insert(table.name.clone()),
                    "duplicate planned Enum table"
                );
                let columns: Vec<SqlRow> = client.query_rows(
                    &format!("SELECT c.name,TYPE_NAME(c.system_type_id),CONVERT(bigint,c.max_length),CONVERT(bigint,c.precision),CONVERT(bigint,c.scale),CONVERT(bigint,c.is_nullable) FROM {}.sys.columns c JOIN {}.sys.tables t ON t.object_id=c.object_id WHERE t.name=@P1 ORDER BY c.column_id", quote_ident(database)?, quote_ident(database)?),
                    &[SqlParam::Text(&table.name)],
                )?;
                ensure!(
                    columns.len() == 2
                        && columns[0].text(0)? == "_IDRRef"
                        && columns[0].text(1)? == "binary"
                        && columns[0].i64(2)? == 16
                        && columns[0].i64(5)? == 0
                        && columns[1].text(0)? == "_EnumOrder"
                        && columns[1].text(1)? == "numeric"
                        && columns[1].i64(3)? == 10
                        && columns[1].i64(4)? == 0
                        && columns[1].i64(5)? == 0,
                    "unexpected physical Enum column layout"
                );
                verify_enum_indexes(client, database, &table)?;
                values.push(enum_rows(client, database, &table.name)?);
            }
        }
    }
    values.sort_by_key(Vec::len);
    ensure!(
        values == [Vec::new(), expected],
        "own publication changed descriptor-ordered generated Enum values"
    );
    let after = catalog(client, database)?;
    let new: BTreeSet<_> = after
        .keys()
        .filter(|name| !before.contains_key(*name))
        .cloned()
        .collect();
    ensure!(
        new == names && new.len() == 2,
        "unexpected new physical relations"
    );
    ensure!(
        before
            .iter()
            .all(|(name, (id, _))| after.get(name).is_some_and(|(actual, _)| actual == id)),
        "existing relation identity changed"
    );
    ensure!(
        after
            .keys()
            .all(|name| !name.to_ascii_lowercase().ends_with("ng")),
        "durable pending relation after publication"
    );
    Ok(())
}

#[test]
#[ignore = "requires explicit local disposable SQL Server, exact own CLI and compact clean-room Enum XML"]
fn first_publication_aborted_after_postconditions_can_repair_and_resume() -> Result<()> {
    let (platform, profile) = match std::env::var("IBCMD_RS_MSSQL_TEST_PROFILE")?.as_str() {
        "83" => (
            "8.3.27.2214",
            MssqlNativePlatformProfile::Platform8_3_27_2214,
        ),
        "85" => ("8.5.1.1529", MssqlNativePlatformProfile::Platform8_5_1_1529),
        _ => bail!("expected explicit 83 or 85 profile"),
    };
    let exe = PathBuf::from(std::env::var("IBCMD_RS_MSSQL_TEST_EXE")?);
    let source = PathBuf::from(std::env::var("IBCMD_RS_MSSQL_TEST_SOURCE")?);
    ensure!(exe.is_absolute() && exe.is_file() && source.is_absolute() && source.is_dir());
    let sha = format!("{:x}", Sha256::digest(fs::read(&exe)?));
    ensure!(
        sha.eq_ignore_ascii_case(&std::env::var("IBCMD_RS_MSSQL_TEST_EXE_SHA256")?),
        "unexpected own CLI digest"
    );
    let version = Command::new(&exe)
        .arg("--version")
        .env("PATH", "")
        .output()?;
    ensure!(
        version.status.success()
            && String::from_utf8_lossy(&version.stdout).starts_with("ibcmd-rs "),
        "expected exact own CLI"
    );
    let expected = expected_values(&source)?;
    let admin = local_sql()?;
    let admin = admin.client().context("local SQL built-in client")?;
    let database = format!("ibcmd_rs_05_884_{}", Uuid::new_v4().simple());
    let scratch = std::env::temp_dir().join(&database);
    ensure!(scratch.is_absolute() && !scratch.exists());
    require_unlinked_directory(scratch.parent().context("fixture scratch parent")?)?;
    ensure!(!matches!(
        database_id(admin, &database)?,
        Some(SqlValue::Int(_))
    ));
    fs::create_dir(&scratch)?;
    let mut fixture = Fixture {
        admin,
        database,
        scratch,
        cleaned: false,
    };
    let result = (|| -> Result<()> {
        fixture.provision()?;
        fs::write(fixture.scratch.join("settings.json"), "{}")?;
        fs::create_dir(fixture.scratch.join("cli-data"))?;
        cli(&exe, &fixture, platform, &["infobase", "create"], None)?;
        cli(
            &exe,
            &fixture,
            platform,
            &["infobase", "config", "import"],
            Some(&source),
        )?;
        let sql = local_sql()?;
        let client = sql
            .client()
            .context("local SQL candidate built-in client")?;
        let before = read(client, &fixture.database)?;
        before.validate()?;
        ensure!(
            before.active.is_empty() && !before.staged.is_empty(),
            "expected an ordinary first stage"
        );
        let tables = catalog(client, &fixture.database)?;
        let shape = catalog_shape(client, &fixture.database)?;
        ensure!(
            tables
                .keys()
                .all(|name| !name.to_ascii_lowercase().ends_with("ng"))
        );
        let mut options = ConfigApplyOptions::new(
            &fixture.database,
            profile,
            |_, _| bail!("unexpected adoption reader"),
            &UnusedActivation,
        );
        options.dry_run = true;
        let planned = plan(&sql, &options)?;
        let script = planned
            .script
            .context("missing first publication transaction")?;
        let end = "COMMIT TRANSACTION;\nEND TRY";
        ensure!(
            script.matches(end).count() == 1
                && script.contains("DELETE FROM dbo.ConfigSave")
                && script.contains("IF @seed_count<>3 THROW"),
            "expected full typed first publication transaction"
        );
        // Inject ONLY after the real DDL, seed DML, final snapshot and
        // postcondition guards have run, immediately before actual COMMIT.
        let interrupted = script.replacen(
            end,
            &format!("THROW 57988,'owned first publication interrupted before commit',1;\n{end}"),
            1,
        );
        let error = client
            .run_script(&interrupted, ScriptVariables::Refuse)
            .expect_err("injected interruption must not commit");
        ensure!(
            format!("{error:#}").contains("owned first publication interrupted before commit"),
            "transaction failed before the injected point: {error:#}"
        );
        assert_same(client, &fixture.database, &before, &tables, &shape)?;
        ensure!(config_repair::mssql(client, &fixture.database)?.nothing_to_repair);
        assert_same(client, &fixture.database, &before, &tables, &shape)?;
        // The external CLI applies with its own session/exclusivity policy,
        // so release this process's SQL connections before launching it.
        drop(sql);
        cli(
            &exe,
            &fixture,
            platform,
            &["infobase", "config", "repair"],
            None,
        )?;
        let sql = local_sql()?;
        assert_same(
            sql.client().context("local SQL post-repair reader")?,
            &fixture.database,
            &before,
            &tables,
            &shape,
        )?;
        drop(sql);
        let apply = [
            "infobase",
            "config",
            "apply",
            "--dynamic=disable",
            "--session-terminate=disable",
        ];
        cli(&exe, &fixture, platform, &apply, None)?;
        let artifact = require_recovery_artifact(&fixture)?;
        let sql = local_sql()?;
        let client = sql.client().context("local SQL output reader")?;
        let output = read(client, &fixture.database)?;
        output.validate()?;
        ensure!(output.staged.is_empty() && !output.active.is_empty());
        // The stage was ordinary, without deletion markers. Publication may
        // normalize clocks, but must retain every other physical CFG part.
        let key = |row: &ibcmd_config_apply::snapshot::StoredRow| {
            (
                row.name.clone(),
                row.part,
                row.attributes,
                row.data_size,
                row.bytes.clone(),
            )
        };
        ensure!(
            before.staged.iter().map(key).collect::<BTreeSet<_>>()
                == output.active.iter().map(key).collect::<BTreeSet<_>>(),
            "resumption changed the prepared configuration parts"
        );
        verify_final(
            client,
            &fixture.database,
            &tables,
            &output,
            expected.clone(),
        )?;
        let published = catalog(client, &fixture.database)?;
        let published_shape = catalog_shape(client, &fixture.database)?;
        for (old, final_rows) in [
            (&shape.0, &published_shape.0),
            (&shape.1, &published_shape.1),
        ] {
            let unchanged = final_rows
                .iter()
                .filter(|r| r.text(0).is_ok_and(|name| tables.contains_key(name)))
                .cloned()
                .collect::<Vec<_>>();
            ensure!(
                *old == unchanged,
                "resumption changed an unrelated physical definition"
            );
        }
        drop(sql);
        cli(&exe, &fixture, platform, &apply, None)?;
        ensure!(
            require_recovery_artifact(&fixture)? == artifact,
            "repeated apply changed committed recovery artifact"
        );
        cli(
            &exe,
            &fixture,
            platform,
            &["infobase", "config", "repair"],
            None,
        )?;
        ensure!(
            require_recovery_artifact(&fixture)? == artifact,
            "repetition changed committed recovery artifact"
        );
        let sql = local_sql()?;
        let client = sql.client().context("local SQL repeat reader")?;
        assert_same(
            client,
            &fixture.database,
            &output,
            &published,
            &published_shape,
        )?;
        verify_final(client, &fixture.database, &tables, &output, expected)?;
        println!(
            "{platform}: injected precommit failure preserved {} stage parts and {} retained tables exactly; resumed {} active parts, two Enum tables, three exact descriptor-generated rows",
            before.staged.len(),
            tables.len(),
            output.active.len()
        );
        Ok(())
    })();
    fixture.cleanup()?;
    result
}
