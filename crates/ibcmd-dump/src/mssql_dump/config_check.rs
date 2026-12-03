//! Read-only metadata integrity verification of one complete main configuration.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    export::{names, object_names, owned_object_names},
    root::{ConfigurationShape, export as root},
};
use ibcmd_restructure::configuration_service::{
    inflate_complete_row, parse_root_plain, parse_version_plain, parse_versions_plain,
    prepublication_clone_names,
};
use ibcmd_restructure::service_cache::configuration_rows as service;

use super::offline_rows::OfflineRows;
use super::{DumpHooks, FileSink, MssqlDumpConfigArgs, config_dump_info, config_save};
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::sql::postgres::{PgClient, PgConnection, PgTarget, decode_bytea};
use crate::sql::{ScriptVariables, SqlExec, SqlSession, SqlValue};

struct Part {
    name: String,
    number: u32,
    total: u64,
    bytes: Vec<u8>,
}

impl From<ibcmd_filedb::ConfigRow> for Part {
    fn from(row: ibcmd_filedb::ConfigRow) -> Self {
        Self {
            name: row.file_name,
            number: row.part_no,
            total: row.data_size,
            bytes: row.binary,
        }
    }
}

/// No physical row is silently discarded because its parts are malformed.
fn assemble(parts: Vec<Part>) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut by_name = BTreeMap::<String, BTreeMap<u32, Part>>::new();
    let mut spellings = BTreeMap::new();
    for part in parts {
        ensure!(!part.name.is_empty(), "empty configuration row name");
        let spelling = spellings
            .entry(part.name.to_ascii_lowercase())
            .or_insert_with(|| part.name.clone());
        ensure!(*spelling == part.name, "ambiguous configuration row name");
        ensure!(
            by_name
                .entry(part.name.clone())
                .or_default()
                .insert(part.number, part)
                .is_none(),
            "duplicate configuration row part"
        );
    }
    by_name
        .into_iter()
        .map(|(name, parts)| {
            let total = parts
                .values()
                .next()
                .context("empty configuration row")?
                .total;
            let mut bytes = Vec::new();
            for (expected, (number, part)) in parts.into_iter().enumerate() {
                ensure!(
                    number as usize == expected && part.total == total,
                    "inconsistent parts of {name}"
                );
                bytes.try_reserve(part.bytes.len())?;
                bytes.extend(part.bytes);
            }
            ensure!(
                bytes.len() as u64 == total,
                "physical length of {name} differs from DataSize"
            );
            Ok((name, bytes))
        })
        .collect()
}

fn memory(rows: BTreeMap<String, Vec<u8>>) -> OfflineRows {
    OfflineRows::from_memory(
        rows.into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes))),
    )
}

fn effective(active: Vec<Part>, staged: Vec<Part>) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut active = assemble(active)?;
    let mut staged = assemble(staged)?;
    // A genuine native apply interruption can leave Config copies named
    // `<row>.new`, while the complete main preparation is still in ConfigSave.
    // Native check sees that preparation even during schema construction. Only
    // the exact verified copies are omitted here; other markers still refuse.
    for name in prepublication_clone_names(&active, &staged)? {
        active.remove(&name);
    }
    config_save::validate_reset_inventory(
        &active.keys().cloned().collect(),
        &BTreeSet::new(),
        None,
    )?;
    // Old dynamic generations retain physical aliases. Check the same logical
    // generation their history selects, not unrelated historical descriptors.
    if active.contains_key(super::DYNAMIC_UPDATE_MARKER_ROW) {
        active = memory(active)
            .with_staged(Vec::<(String, Arc<Vec<u8>>)>::new(), &[])?
            .into_rows()?;
    } else {
        // Native check ignores an orphan historical alias when there is no
        // active history. Never feed that alias to a second storage resolver.
        active.retain(|name, _| !super::dynamic_generation::is_dynamic_generation_alias(name));
    }
    let had_stage = !staged.is_empty();
    // A complete native preparation can retain historical alias/history
    // records. They are not the selected generation of the active table.
    staged.retain(|name, _| {
        name != super::DYNAMIC_UPDATE_MARKER_ROW
            && !super::dynamic_generation::is_dynamic_generation_alias(name)
    });
    ensure!(
        !had_stage || !staged.is_empty(),
        "unclassified preparation without active configuration rows"
    );
    let active_names = active.keys().cloned().collect();
    let staged_names = staged.keys().cloned().collect();
    config_save::validate_reset_inventory(
        &active_names,
        &staged_names,
        staged.get(service::VERSIONS).map(Vec::as_slice),
    )?;
    if !staged.is_empty() {
        let deleted = staged
            .get(service::DELETED)
            .map(|bytes| ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(bytes)?))
            .transpose()?
            .unwrap_or_default();
        for (_, flag) in &deleted {
            ibcmd_module_blob::DeletedEntryKind::from_wire(*flag)
                .with_context(|| format!("unclassified deletion flag {flag}"))?;
        }
        active = memory(active)
            .with_staged(
                staged
                    .into_iter()
                    .map(|(name, bytes)| (name, Arc::new(bytes))),
                &[],
            )?
            .into_rows()?;
        // The deletion list belongs to preparation, not to the main metadata graph.
        active.remove(service::DELETED);
        // Native check accepts redundant entries and already-absent row
        // names for both measured flags. It refuses deletion of a row
        // still present in the effective configuration, even in a complete
        // versions inventory. Inline metadata identities are not row names.
        let effective_names = active
            .keys()
            .map(|name| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        for (name, _) in deleted {
            ensure!(
                !effective_names.contains(&name),
                "deletion references an effective configuration row {name}"
            );
        }
    }
    if !active.is_empty() {
        let versions = active
            .get(service::VERSIONS)
            .context("no effective versions row")?;
        config_dump_info::validate_effective_inventory(
            versions,
            &active.keys().cloned().collect(),
        )?;
        parse_versions_plain(&inflate_complete_row(versions)?)?;
        parse_version_plain(&inflate_complete_row(
            active
                .get(service::VERSION)
                .context("no effective version row")?,
        )?)?;
    }
    Ok(active)
}

fn pg_part(row: &[Option<Vec<u8>>]) -> Result<Part> {
    let text = |index: usize| -> Result<&str> {
        Ok(std::str::from_utf8(
            row.get(index)
                .and_then(Option::as_deref)
                .context("missing metadata check row field")?,
        )?)
    };
    Ok(Part {
        name: text(0)?.to_owned(),
        number: text(1)?.parse()?,
        total: text(2)?.parse()?,
        bytes: match row.get(3).and_then(Option::as_deref) {
            Some(value) => decode_bytea(value)?,
            None => Vec::new(),
        },
    })
}

fn pg_table(connection: &mut PgConnection, table: &str) -> Result<Vec<Part>> {
    let mut parts = Vec::new();
    connection.query(
        &format!(
            "SELECT filename::text,partno,datasize,encode(binarydata,'hex') FROM ONLY {table}"
        ),
        &mut |row| {
            crate::cancel::check()?;
            parts.push(pg_part(&row)?);
            Ok(())
        },
    )?;
    Ok(parts)
}

fn pg(target: &PgTarget) -> Result<(Vec<Part>, Vec<Part>)> {
    PgClient::new(target.clone()).with_session(|connection| {
        connection.query(
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
            &mut |_| Ok(()),
        )?;
        let result = (|| {
            connection.query("SET LOCAL search_path=pg_catalog,public", &mut |_| Ok(()))?;
            connection.query("SET LOCAL row_security=off", &mut |_| Ok(()))?;
            connection.query(
                "LOCK TABLE public.config,public.configsave IN ACCESS SHARE MODE",
                &mut |_| Ok(()),
            )?;
            let mut ordinary = false;
            connection.query(
                "SELECT count(*)=2 AND NOT EXISTS (SELECT 1 FROM pg_inherits WHERE inhparent IN ('public.config'::regclass,'public.configsave'::regclass) OR inhrelid IN ('public.config'::regclass,'public.configsave'::regclass)) FROM pg_class WHERE oid IN ('public.config'::regclass,'public.configsave'::regclass) AND relkind='r' AND NOT relrowsecurity",
                &mut |row| {
                    ordinary = row.first().and_then(Option::as_deref) == Some(b"t");
                    Ok(())
                },
            )?;
            ensure!(ordinary, "metadata check requires ordinary, unfiltered configuration tables");
            Ok((
                pg_table(connection, "public.config")?,
                pg_table(connection, "public.configsave")?,
            ))
        })();
        match result {
            Ok(rows) => {
                connection.query("COMMIT", &mut |_| Ok(()))?;
                Ok(rows)
            }
            Err(error) => {
                let _ = connection.query("ROLLBACK", &mut |_| Ok(()));
                Err(error)
            }
        }
    })
}

fn sql_table(session: &mut dyn SqlSession, table: &str) -> Result<Vec<Part>> {
    let mut parts = Vec::new();
    session.read_rows(&format!("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(varbinary(max),BinaryData) FROM {table}"), &[], &mut |row| {
        crate::cancel::check()?;
        parts.push(Part { name: row.text(0)?.to_owned(), number: u32::try_from(row.i64(1)?)?, total: u64::try_from(row.i64(2)?)?, bytes: match row.value(3)? { SqlValue::Null => Vec::new(), _ => row.binary(3)?.to_vec() } });
        Ok(())
    })?;
    Ok(parts)
}

fn mssql(sql: &SqlExec, database: &str) -> Result<(Vec<Part>, Vec<Part>)> {
    let client = sql
        .client()
        .context("metadata check requires the built-in SQL Server client")?;
    let database = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    // Held shared table locks bind both complete censuses to a single read.
    // Neither the work nor its observer writes any database rows.
    let work = format!(
        "USE {database}; SET XACT_ABORT ON; SET NOCOUNT ON; SET LOCK_TIMEOUT 0; BEGIN TRANSACTION;\n\
        IF OBJECT_ID(N'dbo.Config',N'U') IS NULL OR OBJECT_ID(N'dbo.ConfigSave',N'U') IS NULL THROW 57340,'missing main configuration tables',1;\n\
        IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') AND ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)<>1) THROW 57342,'metadata check requires complete database metadata and security visibility',1;\n\
        DECLARE @active bigint,@saved bigint;\n\
        SELECT @active=COUNT_BIG(*) FROM dbo.Config WITH(TABLOCK,HOLDLOCK);\n\
        SELECT @saved=COUNT_BIG(*) FROM dbo.ConfigSave WITH(TABLOCK,HOLDLOCK);\n\
        IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL EXEC(N'IF EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.security_policies s ON s.object_id=p.object_id WHERE s.is_enabled=1 AND p.target_object_id IN (OBJECT_ID(N''dbo.Config''),OBJECT_ID(N''dbo.ConfigSave''))) THROW 57342,''unclassified configuration row-level security'',1;');"
    );
    let mut snapshot = None;
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
        snapshot = Some((
            sql_table(session, "dbo.Config")?,
            sql_table(session, "dbo.ConfigSave")?,
        ));
        Ok(())
    })?;
    snapshot.context("metadata check did not read a transaction-held snapshot")
}

fn descriptor(rows: &BTreeMap<String, Vec<u8>>, uuid: &str) -> Result<Brace> {
    let bytes = rows
        .get(uuid)
        .with_context(|| format!("declared metadata descriptor {uuid} is absent"))?;
    parse_row_strict(&inflate_complete_row(bytes)?)
        .with_context(|| format!("invalid metadata descriptor {uuid}"))
}

/// The exact declared graph, including owned form/template/subsystem and EDS
/// descriptor rows, must be closed. Typed names validate the measured layouts;
/// every recognized child group must have valid counts and UUIDs.
fn graph(rows: &BTreeMap<String, Vec<u8>>) -> Result<InfobaseConfigSourceVersion> {
    if rows.is_empty() {
        return Ok(InfobaseConfigSourceVersion::V2_20);
    }
    // The root service has a legitimate empty signature field on both native
    // builds. Its own schema reader handles that exact envelope; descriptor
    // rows still require complete braced syntax.
    let root_id = parse_root_plain(&inflate_complete_row(
        rows.get(service::ROOT).context("no effective root row")?,
    )?)?
    .configuration_uuid;
    let configuration = descriptor(rows, &root_id)?;
    let facts = root::configuration_service_facts(&configuration)?;
    ensure!(
        facts.uuid == root_id,
        "configuration identity differs from root"
    );
    let mut seen = BTreeSet::from([root_id]);
    let mut pending = root::top_level_objects(&configuration)?
        .into_iter()
        .map(|(kind, id)| (kind, id, None::<String>))
        .collect::<Vec<_>>();
    while let Some((kind, id, owner)) = pending.pop() {
        crate::cancel::check()?;
        let id = uuid::Uuid::parse_str(&id)?;
        ensure!(
            !id.is_nil() && seen.insert(id.to_string()),
            "duplicate or nil metadata descriptor identity {id}"
        );
        let id = id.to_string();
        let row = descriptor(rows, &id)?;
        let (identity, full_name) = if let Some(owner) = owner {
            let object = owned_object_names(&kind, &row, &owner)?;
            (object.uuid, object.full_name)
        } else if names::has_names(&kind) {
            let object = object_names(&kind, &row)?;
            (object.uuid, object.full_name)
        } else {
            let (uuid, name) =
                names::own_header(&row).context("metadata descriptor has no own header")?;
            (uuid, format!("{kind}.{name}"))
        };
        ensure!(
            identity.eq_ignore_ascii_case(&id),
            "metadata descriptor identity differs from its declared UUID {id}"
        );
        for (child_kind, child_id) in names::owned_objects_strict(&row)? {
            pending.push((child_kind.to_owned(), child_id, Some(full_name.clone())));
        }
    }
    Ok(
        if root::stored_shape(&configuration)? == ConfigurationShape::V76 {
            InfobaseConfigSourceVersion::V2_21
        } else {
            InfobaseConfigSourceVersion::V2_20
        },
    )
}

/// The captured effective configuration and its validated descriptor graph.
pub struct CheckedRows {
    pub source_version: InfobaseConfigSourceVersion,
    rows: BTreeMap<String, Arc<Vec<u8>>>,
}

/// Capture and check the physical tables once. No later descriptor read can
/// observe a changed generation or accidentally reopen a different target.
pub fn capture(
    sql: &SqlExec,
    database: &str,
    file: Option<&Path>,
    postgres: Option<&PgTarget>,
) -> Result<CheckedRows> {
    let (active, staged) = if let Some(path) = file {
        let mut db = ibcmd_filedb::FileDb::open(path)?;
        (
            db.config_rows("CONFIG")?
                .into_iter()
                .map(Part::from)
                .collect(),
            db.config_rows("CONFIGSAVE")?
                .into_iter()
                .map(Part::from)
                .collect(),
        )
    } else if let Some(target) = postgres {
        pg(target)?
    } else {
        mssql(sql, database)?
    };
    let rows = effective(active, staged).context("Нарушена целостность структуры конфигурации")?;
    let source_version = graph(&rows).context("Нарушена целостность структуры конфигурации")?;
    Ok(CheckedRows {
        source_version,
        rows: rows
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(bytes)))
            .collect(),
    })
}

struct Discard;
impl FileSink for Discard {
    fn accept(&self, _path: &Path, _bytes: &[u8]) -> Result<()> {
        Ok(())
    }
}

impl CheckedRows {
    /// Reuse strict typed root metadata extraction on these same bytes, not
    /// an actual export. The sink writes nothing, including when conversion fails.
    pub fn verify(self, mut args: MssqlDumpConfigArgs) -> Result<()> {
        if self.rows.is_empty() {
            return Ok(());
        }
        // A diagnostic export override must never stand in for the captured
        // infobase's own bytes, or write out a separate research artifact.
        for variable in [
            "IBCMD_RS_ROW_OVERRIDE_DIR",
            "IBCMD_RS_FORM_BODY_OVERRIDE_DIR",
            "IBCMD_RS_EXTENSION_MODE",
            "IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT",
            "IBCMD_RS_PROFILE_INDEXES_ONLY",
        ] {
            ensure!(
                std::env::var_os(variable).is_none(),
                "metadata check cannot use the research override {variable}"
            );
        }
        args.source_version = self.source_version;
        args.extract_module_text = false;
        args.extract_metadata_xml = true;
        args.require_complete_root_metadata = true;
        args.require_complete_source_assets = false;
        args.collect_all_source_asset_diagnostics = false;
        args.no_binary_rows = true;
        args.include_config_save = false;
        args.main_configuration = true;
        args.rows_dir = None;
        args.file_infobase = None;
        args.postgres = None;
        args.postgres_snapshot = None;
        args.sqlcmd = None;
        args.bcp_executable = None;
        args.runtime_journal = None;
        args.platform = None;
        args.sql_user = None;
        args.sql_pwd = None;
        args.file_names.clear();
        args.file_name_lists.clear();
        args.objects.clear();
        args.base = None;
        args.sync = false;
        args.write_binary_rows = false;
        args.write_manifest = false;
        super::dump_config_with(
            &args,
            DumpHooks {
                rows_snapshot: Some(Arc::new(self.rows)),
                sql: Some(SqlExec::detached(
                    "metadata check uses immutable captured rows",
                )),
                sink: Some(Arc::new(Discard)),
                ..DumpHooks::default()
            },
        )
        .context("Нарушена целостность структуры конфигурации")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, number: u32, total: u64, bytes: &[u8]) -> Part {
        Part {
            name: name.to_owned(),
            number,
            total,
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn check_physical_parts_require_complete_unique_rows() {
        assert_eq!(
            assemble(vec![part("root", 1, 4, b"cd"), part("root", 0, 4, b"ab")]).unwrap()["root"],
            b"abcd"
        );
        for invalid in [
            vec![part("root", 1, 2, b"ab")],
            vec![part("root", 0, 3, b"ab")],
            vec![part("root", 0, 4, b"ab"), part("root", 1, 2, b"cd")],
            vec![part("root", 0, 2, b"ab"), part("root", 0, 2, b"cd")],
            vec![part("root", 0, 1, b"a"), part("Root", 0, 1, b"b")],
        ] {
            assert!(assemble(invalid).is_err());
        }
    }

    #[test]
    fn check_never_treats_a_nonempty_incomplete_stage_as_empty_configuration() {
        assert!(effective(Vec::new(), Vec::new()).unwrap().is_empty());
        assert!(effective(Vec::new(), vec![part("root", 0, 2, b"ab")]).is_err());
        assert!(effective(vec![part("root", 0, 2, b"ab")], Vec::new()).is_err());
    }

    #[test]
    fn check_reads_exact_prepublication_clones_but_rejects_a_different_preimage() {
        use ibcmd_restructure::names::deflate;
        let generation = "11111111-1111-4111-8111-111111111111";
        let encoded = [
            ("root", format!("{{2,{generation},}}")),
            ("version", "{{216,0,{80327,0}}}".to_owned()),
            ("versions", format!("{{1,1,\"\",{generation}}}")),
        ];
        let staged = encoded
            .iter()
            .map(|(name, plain)| {
                let bytes = deflate(plain.as_bytes()).unwrap();
                part(name, 0, bytes.len() as u64, &bytes)
            })
            .collect::<Vec<_>>();
        let copies = staged
            .iter()
            .map(|row| {
                part(
                    &format!("{}.new", &row.name),
                    row.number,
                    row.total,
                    &row.bytes,
                )
            })
            .collect::<Vec<_>>();
        let expected = effective(
            Vec::new(),
            staged
                .iter()
                .map(|row| part(&row.name, row.number, row.total, &row.bytes))
                .collect(),
        )
        .unwrap();
        let mut different = copies
            .iter()
            .map(|row| part(&row.name, row.number, row.total, &row.bytes))
            .collect::<Vec<_>>();
        different[0].bytes[0] ^= 1;
        assert!(
            effective(
                different,
                staged
                    .iter()
                    .map(|row| part(&row.name, row.number, row.total, &row.bytes))
                    .collect()
            )
            .is_err()
        );
        assert_eq!(effective(copies, staged).unwrap(), expected);
    }
}
