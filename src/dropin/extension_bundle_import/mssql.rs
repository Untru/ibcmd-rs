//! Complete existing extension preparation using one dedicated SQL Server
//! publication transaction. Capture and final writer share the exact held
//! relation census; all preimages are rebound under exclusive locks.
use super::*;
use crate::{
    dropin::{
        extension_query::{ClientReadSession, mssql_inventory},
        extension_save::{
            read_archive,
            sql::{mssql_layout, mssql_parts, mssql_settled},
        },
        generation_id::{mssql_extension_stage_admission, with_mssql_extension_stage_reader},
    },
    mssql_extensions::inventory::local_stage_members,
    sql::{
        ScriptVariables, SqlClient, SqlExec, SqlOptions, SqlParam, SqlRow, SqlSession, SqlValue,
    },
};
use sha2::Sha256;
#[path = "mssql_activation.rs"]
mod activation_writer;
pub(super) use activation_writer::apply_existing;
pub(crate) use activation_writer::first::{apply_first, stage_xml_first};
#[cfg(test)]
#[path = "mssql_tests.rs"]
mod tests;

trait ReadRows {
    fn read(
        &mut self,
        statement: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()>;
    fn single(&mut self, statement: &str, params: &[SqlParam<'_>], width: usize) -> Result<SqlRow> {
        let mut observed = None;
        self.read(statement, params, &mut |row| {
            ensure!(
                observed.is_none() && row.values.len() == width,
                "invalid MSSQL extension receipt"
            );
            observed = Some(row);
            Ok(())
        })?;
        observed.context("missing MSSQL extension receipt")
    }
}
struct ClientReader<'a>(&'a dyn SqlClient);
impl ReadRows for ClientReader<'_> {
    fn read(
        &mut self,
        statement: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        self.0.read_rows(statement, params, each)
    }
}
struct SessionReader<'a>(&'a mut dyn SqlSession);
impl ReadRows for SessionReader<'_> {
    fn read(
        &mut self,
        statement: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> Result<()>,
    ) -> Result<()> {
        self.0.read_rows(statement, params, each)
    }
}

fn catalog(read: &mut impl ReadRows, database: &str) -> Result<Vec<i64>> {
    let length = Layout::MSSQL_STAGE_RELATIONS.len();
    let row = read.single(
        &mssql_extension_stage_admission(),
        &[SqlParam::Text(database)],
        length + 4,
    )?;
    ensure!(
        row.i64(0)? == 1
            && row.i64(1)? == 1
            && row.i64(length + 2)? == 0
            && row.i64(length + 3)? == 0,
        "MSSQL extension requires visible ordinary unfiltered storage"
    );
    let mut identities = Vec::new();
    identities.try_reserve_exact(length)?;
    for index in 0..length {
        let id = row.i64(index + 2)?;
        ensure!(
            id > 0 && !identities.contains(&id),
            "unclassified MSSQL extension relation identity"
        );
        identities.push(id);
    }
    Ok(identities)
}

fn lock(
    read: &mut impl ReadRows,
    database: &str,
) -> Result<(Vec<i64>, BTreeMap<&'static str, u64>)> {
    // Ordinary catalog admission precedes every table lock, so views cannot
    // acquire locks on unrelated objects. Repeat exact identities afterwards.
    let ids = catalog(read, database)?;
    let mut counts = BTreeMap::new();
    let escaped = database.replace(']', "]]");
    for &table in Layout::MSSQL_STAGE_RELATIONS {
        crate::cancel::check()?;
        let row=read.single(&format!("SELECT COUNT_BIG(*) FROM [{escaped}].dbo.[{table}] WITH(TABLOCKX,HOLDLOCK) OPTION (EXPAND VIEWS)"),&[],1)?;
        counts.insert(table, u64::try_from(row.i64(0)?)?);
    }
    ensure!(
        catalog(read, database)? == ids,
        "MSSQL extension relation identities changed before write lock"
    );
    Ok((ids, counts))
}

const TARGET_COLUMNS: &str = "SELECT CONVERT(bigint,c.column_id),c.name,t.name,CONVERT(bigint,c.max_length),CONVERT(bigint,c.precision),CONVERT(bigint,c.scale),CONVERT(bigint,CASE WHEN c.is_nullable=0 AND c.is_computed=0 AND c.is_identity=0 AND c.is_sparse=0 AND c.is_column_set=0 AND c.is_rowguidcol=0 AND c.is_hidden=0 AND c.is_filestream=0 AND c.generated_always_type=0 AND c.user_type_id=c.system_type_id AND t.is_user_defined=0 AND c.default_object_id=0 AND c.rule_object_id=0 THEN 1 ELSE 0 END) FROM sys.columns c JOIN sys.types t ON t.user_type_id=c.user_type_id WHERE c.object_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U')";
const TARGET_INDEX: &str = r#"SELECT CONVERT(bigint,CASE WHEN
 (SELECT COUNT_BIG(*) FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U') AND index_id>0)=1
 AND EXISTS(SELECT 1 FROM sys.indexes i WHERE i.object_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U') AND i.name=N'ByNameNo_ConfigCASSave' AND i.type=1 AND i.is_primary_key=1 AND i.is_unique=1 AND i.has_filter=0 AND i.is_disabled=0 AND i.is_hypothetical=0
 AND (SELECT COUNT_BIG(*) FROM sys.index_columns c WHERE c.object_id=i.object_id AND c.index_id=i.index_id)=2
 AND EXISTS(SELECT 1 FROM sys.index_columns c JOIN sys.columns f ON f.object_id=c.object_id AND f.column_id=c.column_id WHERE c.object_id=i.object_id AND c.index_id=i.index_id AND c.key_ordinal=1 AND c.is_descending_key=0 AND c.is_included_column=0 AND f.name=N'FileName')
 AND EXISTS(SELECT 1 FROM sys.index_columns c JOIN sys.columns f ON f.object_id=c.object_id AND f.column_id=c.column_id WHERE c.object_id=i.object_id AND c.index_id=i.index_id AND c.key_ordinal=2 AND c.is_descending_key=0 AND c.is_included_column=0 AND f.name=N'PartNo'))
 AND (SELECT COUNT_BIG(*) FROM sys.key_constraints WHERE parent_object_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U') AND type='PK')=1
 AND NOT EXISTS(SELECT 1 FROM sys.check_constraints WHERE parent_object_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U'))
 AND NOT EXISTS(SELECT 1 FROM sys.foreign_keys WHERE parent_object_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U') OR referenced_object_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U'))
 AND NOT EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo.ConfigCASSave',N'U'))
 THEN 1 ELSE 0 END)"#;

fn layout(read: &mut impl ReadRows) -> Result<()> {
    layout_for(read, false)
}

fn layout_for(read: &mut impl ReadRows, active: bool) -> Result<()> {
    let columns = if active {
        TARGET_COLUMNS.replace("ConfigCASSave", "ConfigCAS")
    } else {
        TARGET_COLUMNS.to_owned()
    };
    let index = if active {
        TARGET_INDEX.replace("ConfigCASSave", "ConfigCAS")
    } else {
        TARGET_INDEX.to_owned()
    };
    let mut seen = BTreeSet::new();
    read.read(&columns, &[], &mut |row| {
        ensure!(row.values.len() == 7, "invalid MSSQL stage column census");
        let ordinal = usize::try_from(row.i64(0)?)?;
        ensure!(
            seen.insert(ordinal)
                && ordinal
                    .checked_sub(1)
                    .and_then(|index| Layout::MSSQL_STORAGE_COLUMNS.get(index))
                    == Some(&(
                        row.text(1)?,
                        row.text(2)?,
                        row.i64(3)?,
                        row.i64(4)?,
                        row.i64(5)?
                    ))
                && row.i64(6)? == 1,
            "unmeasured ordinary ConfigCASSave column"
        );
        Ok(())
    })?;
    ensure!(
        seen.len() == Layout::MSSQL_STORAGE_COLUMNS.len()
            && read.single(&index, &[], 1)?.i64(0)? == 1,
        "unmeasured MSSQL Config-family write layout"
    );
    Ok(())
}

const STORAGE_PROJECTION: &str = "CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(nvarchar(19),Creation,126),CONVERT(nvarchar(19),Modified,126),CONVERT(bigint,Attributes),CONVERT(bigint,DataSize),CONVERT(varbinary(max),BinaryData),CONVERT(bigint,DATALENGTH(BinaryData))";
const REGISTRY_PROJECTION: &str = "CONVERT(varbinary(max),_IDRRef),CONVERT(bigint,_ExtensionOrder),CONVERT(nvarchar(max),_ExtName),CONVERT(nvarchar(19),_UpdateTime,126),CONVERT(bigint,_ExtensionUsePurpose),CONVERT(bigint,_ExtensionScope),CONVERT(varbinary(max),_ExtensionZippedInfo),CONVERT(nvarchar(max),_MasterNode),CONVERT(varbinary(max),_UsedInDistributedInfoBase),CONVERT(varbinary(max),_Version)";

fn row_digest(row: &SqlRow, width: usize) -> Result<[u8; 32]> {
    ensure!(
        row.values.len() == width,
        "unclassified MSSQL extension retained row"
    );
    let mut hash = Sha256::new();
    for value in &row.values {
        let scalar;
        let (kind, bytes) = match value {
            SqlValue::Text(s) => (1u8, s.as_bytes()),
            SqlValue::Binary(b) => (2, b.as_slice()),
            SqlValue::Int(n) => {
                scalar = n.to_le_bytes();
                (3, &scalar[..])
            }
            _ => anyhow::bail!("unclassified MSSQL extension retained field"),
        };
        hash.update([kind]);
        hash.update((bytes.len() as u64).to_le_bytes());
        for chunk in bytes.chunks(8192) {
            crate::cancel::check()?;
            hash.update(chunk);
        }
    }
    Ok(hash.finalize().into())
}

fn retained(read: &mut impl ReadRows, counts: &BTreeMap<&'static str, u64>) -> Result<[u8; 32]> {
    retained_except(read, counts, &["ConfigCASSave"])
}

fn retained_except(
    read: &mut impl ReadRows,
    counts: &BTreeMap<&'static str, u64>,
    excluded: &[&str],
) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut markers = BTreeSet::new();
    let mut registry_markers = BTreeSet::new();
    for &table in Layout::MSSQL_STAGE_RELATIONS {
        if excluded.contains(&table) {
            continue;
        }
        let (projection, width) = match table {
            "Config" | "ConfigSave" | "ConfigCAS" | "Params" => (STORAGE_PROJECTION, 8),
            "_ExtensionsInfo" | "_ExtensionsInfoNGS" => (REGISTRY_PROJECTION, 10),
            "DBSchema" => ("CONVERT(varbinary(max),SerializedData)", 1),
            "SchemaStorage" => (
                "CONVERT(bigint,SchemaID),CONVERT(bigint,Status),CONVERT(varbinary(max),CurrentSchema),CONVERT(varbinary(max),NewGenCreated),CONVERT(varbinary(max),NewGenDropped)",
                5,
            ),
            "_YearOffset" => ("CONVERT(bigint,Offset)", 1),
            "_ExtensionsRestruct" | "_ExtensionsRestructNGS" => {
                ensure!(
                    counts.get(table) == Some(&0)
                        && read
                            .single(
                                &format!(
                                    "SELECT COUNT_BIG(*) FROM dbo.{table} OPTION (EXPAND VIEWS)"
                                ),
                                &[],
                                1
                            )?
                            .i64(0)?
                            == 0,
                    "unfinished extension restructuring state"
                );
                hash.update((table.len() as u64).to_le_bytes());
                hash.update(table.as_bytes());
                hash.update(0u64.to_le_bytes());
                continue;
            }
            _ => anyhow::bail!("unclassified MSSQL extension relation"),
        };
        let mut rows = Vec::new();
        let mut census = super::physical_census::Census::default();
        read.read(
            &format!("SELECT {projection} FROM dbo.{table} OPTION (EXPAND VIEWS)"),
            &[],
            &mut |row| {
                if matches!(table, "Config" | "ConfigCAS") {
                    ensure!(
                        row.values.len() == 8,
                        "unclassified MSSQL physical storage row"
                    );
                    let bytes = u64::try_from(row.binary(6)?.len())?;
                    ensure!(
                        bytes == u64::try_from(row.i64(7)?)?,
                        "MSSQL physical payload length differs"
                    );
                    let name = row.text(0)?;
                    if table == "ConfigCAS" && name.starts_with("dbStruFinal") {
                        ensure!(
                            row.i64(1)? == 0
                                && row.i64(4)? == 0
                                && row.i64(5)? == 0
                                && bytes == 0
                                && markers.insert(name.to_owned()),
                            "unclassified MSSQL extension final marker"
                        );
                    } else {
                        census.add(
                            table == "ConfigCAS",
                            name,
                            u32::try_from(row.i64(1)?)?,
                            u64::try_from(row.i64(5)?)?,
                            u32::from(u16::from_ne_bytes(
                                i16::try_from(row.i64(4)?)?.to_ne_bytes(),
                            )),
                            Some(bytes),
                        )?;
                    }
                }
                if table == "_ExtensionsInfo" {
                    let id: [u8; 16] = row
                        .binary(0)?
                        .try_into()
                        .context("invalid retained extension registry identity")?;
                    ensure!(
                        registry_markers.insert(activation::mssql_final_marker(id)),
                        "ambiguous retained extension registry identity"
                    );
                }
                rows.try_reserve(1)?;
                rows.push(row_digest(&row, width)?);
                Ok(())
            },
        )?;
        census.finish()?;
        ensure!(
            counts.get(table) == Some(&(rows.len() as u64)),
            "MSSQL extension retained row census differs: {table}"
        );
        rows.sort_unstable();
        hash.update((table.len() as u64).to_le_bytes());
        hash.update(table.as_bytes());
        hash.update((rows.len() as u64).to_le_bytes());
        for row in rows {
            hash.update(row);
        }
    }
    ensure!(
        markers.is_subset(&registry_markers),
        "unowned MSSQL extension final marker"
    );
    Ok(hash.finalize().into())
}

struct Capture {
    ids: Vec<i64>,
    counts: BTreeMap<&'static str, u64>,
    hash: [u8; 32],
    offset: i32,
    plan: StagePlan,
}

fn year_offset(read: &mut impl ReadRows) -> Result<i32> {
    let offset = i32::try_from(
        read.single(
            "SELECT CONVERT(bigint,Offset) FROM dbo._YearOffset OPTION (EXPAND VIEWS)",
            &[],
            1,
        )?
        .i64(0)?,
    )?;
    ensure!(
        matches!(offset, 0 | 2000),
        "unclassified SQL Server extension stage date offset"
    );
    Ok(offset)
}

fn capture(
    sql: &SqlExec,
    counts: &BTreeMap<&'static str, u64>,
    common: &Common,
    config: &ConnectionConfig,
    input: &mut Input,
    temporary: Option<&Path>,
) -> Result<Capture> {
    let database = &config.db_name;
    let client = sql
        .client()
        .context("extension stage requires held built-in SQL Server reader")?;
    let mut session = ClientReadSession(client);
    mssql_layout(&mut session)?;
    mssql_settled(&mut session, counts)?;
    let mut reader = ClientReader(client);
    layout(&mut reader)?;
    let ids = catalog(&mut reader, database)?;
    let offset = year_offset(&mut reader)?;
    let hash = retained(&mut reader, counts)?;
    let inventory = local_stage_members(&mssql_inventory(
        sql,
        counts["_ExtensionsInfo"],
        counts["_ExtensionsInfoNGS"],
    )?)?;
    if inventory.is_empty()
        && let Input::Named { name, archive, .. } = input
    {
        ensure!(
            crate::dropin::first_profile::existing_platform(common, config)?
                .is_some_and(|p| p.display() == "8.3.27.2214"),
            "first SQL installation requires explicit 8.3.27.2214"
        );
        let plan = activation_writer::first::plan_stage(
            sql,
            config,
            counts,
            name,
            None,
            Some(archive),
            temporary,
        )?;
        return Ok(Capture {
            ids,
            counts: counts.clone(),
            hash,
            offset,
            plan,
        });
    }
    input.require_inventory(&inventory)?;
    let mut plan = StagePlan::default();
    if !inventory.is_empty() {
        let mut members = Vec::new();
        members.try_reserve_exact(inventory.len())?;
        for (name, physical_id, root) in inventory {
            let active = Archive::from_active(read_archive(cas_digest(root)?, None, |hashes| {
                hashes
                    .iter()
                    .map(|&hash| Ok((hash, mssql_parts(&mut session, hash, counts["ConfigCAS"])?)))
                    .collect()
            })?)?;
            ensure!(
                input.version() == Some(active.version),
                "captured MSSQL extension profile differs from source"
            );
            members.push(Member {
                name,
                physical_id,
                active,
            });
        }
        let base = crate::mssql_dump::extension::mssql_active_extension_base_provider(
            sql,
            counts["Config"],
        )?;
        for member in members {
            let candidate =
                input.plan_member(&member, base.clone(), "storage:mssql-configcas", temporary)?;
            plan.add(member, candidate)?;
        }
    }
    input.verify()?;
    Ok(Capture {
        ids,
        counts: counts.clone(),
        hash,
        offset,
        plan,
    })
}

fn verify_rows(read: &mut impl ReadRows, plan: &StagePlan, clock: &str) -> Result<()> {
    let mut seen = BTreeSet::new();
    read.read(
        &format!("SELECT {STORAGE_PROJECTION} FROM dbo.ConfigCASSave OPTION (EXPAND VIEWS)"),
        &[],
        &mut |row| {
            ensure!(
                row.values.len() == 8,
                "invalid MSSQL extension staged row width"
            );
            let name = row.text(0)?;
            let expected = plan
                .rows
                .get(name)
                .context("unexpected MSSQL extension stage row")?;
            ensure!(
                seen.insert(name.to_owned())
                    && row.i64(1)? == 0
                    && row.text(2)? == clock
                    && row.text(3)? == clock
                    && row.i64(4)? == 0
                    && usize::try_from(row.i64(5)?)? == expected.len()
                    && row.binary(6)? == expected.as_slice()
                    && usize::try_from(row.i64(7)?)? == expected.len(),
                "MSSQL physical extension stage postimage differs"
            );
            Ok(())
        },
    )?;
    ensure!(
        seen.iter().eq(plan.rows.keys()),
        "MSSQL extension stage row census differs"
    );
    Ok(())
}

fn write_held(
    read: &mut impl ReadRows,
    database: &str,
    capture: &Capture,
    check_source: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    let (ids, counts) = lock(read, database)?;
    ensure!(
        ids == capture.ids && counts == capture.counts && counts.get("ConfigCASSave") == Some(&0),
        "MSSQL extension stage physical preimage changed"
    );
    layout(read)?;
    ensure!(
        year_offset(read)? == capture.offset && retained(read, &counts)? == capture.hash,
        "MSSQL extension retained physical preimage changed"
    );
    check_source()?;
    crate::cancel::check()?;
    let clock = if capture.plan.rows.is_empty() {
        String::new()
    } else {
        let value=read.single("SELECT CONVERT(nvarchar(19),CONVERT(datetime2(0),DATEADD(year,@P1,SYSUTCDATETIME())),126)",&[SqlParam::I32(capture.offset)],1)?.text(0)?.to_owned();
        super::sql::validate_clock(&value, b'T')?;
        value
    };
    for (name, bytes) in &capture.plan.rows {
        crate::cancel::check()?;
        let row=read.single("INSERT INTO dbo.ConfigCASSave (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) OUTPUT CONVERT(varbinary(256),inserted.FileName) VALUES (@P1,CONVERT(datetime2(0),@P2,126),CONVERT(datetime2(0),@P2,126),@P3,@P4,@P5,@P6)",&[SqlParam::Text(name),SqlParam::Text(&clock),SqlParam::I32(0),SqlParam::I64(i64::try_from(bytes.len())?),SqlParam::Binary(bytes),SqlParam::I32(0)],1)?;
        let expected = name
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        ensure!(
            row.binary(0)? == expected,
            "MSSQL extension INSERT receipt differs from exact physical filename"
        );
    }
    layout(read)?;
    verify_rows(read, &capture.plan, &clock)?;
    ensure!(
        catalog(read, database)? == ids && retained(read, &counts)? == capture.hash,
        "MSSQL extension retained state changed in transaction"
    );
    check_source()?;
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn stage(
    common: &Common,
    config: &ConnectionConfig,
    input: &mut Input,
    temporary: Option<&Path>,
) -> Result<StagePlan> {
    let database = &config.db_name;
    ensure!(
        !database.is_empty() && !database.contains('\0'),
        "invalid local SQL Server target"
    );
    let captured = with_mssql_extension_stage_reader(common, config, |sql, counts| {
        capture(sql, counts, common, config, input, temporary)
    })?;
    input.verify()?;
    if captured.plan.rows.is_empty() {
        return Ok(captured.plan);
    }
    let server = crate::dropin::sql_server_name(&config.db_server);
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &server,
        user: config.db_user.as_deref(),
        password: config.db_pwd.as_deref(),
        password_env: common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
        trust_server_certificate: common.trust_server_certificate
            || config.trust_server_certificate,
    })?;
    let client = sql
        .client()
        .context("extension stage requires built-in SQL Server client")?;
    publish_capture(client, database, &captured, &mut || input.verify())?;
    Ok(captured.plan)
}

fn publish_capture(
    client: &dyn SqlClient,
    database: &str,
    captured: &Capture,
    check_source: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    if captured.plan.rows.is_empty() {
        return check_source();
    }
    let work = format!(
        "USE [{}]; SET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0; SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; BEGIN TRANSACTION;",
        database.replace(']', "]]")
    );
    client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut |session| {
        write_held(
            &mut SessionReader(session),
            database,
            captured,
            check_source,
        )
    })?;
    Ok(())
}
