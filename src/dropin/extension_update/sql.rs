//! Transaction owners for local extension registry mutation.
use super::{CasPart, ExtensionUpdateRequest, plan, validate_scope, verify_cas_graph};
use crate::dropin::extension_query::{
    mssql_layout, pg_binary, pg_number, pg_text, postgres_layout, reserve_entries,
};
use crate::sql::{
    ScriptVariables, SqlExec, SqlParam, SqlSession,
    postgres::{PgClient, PgConnection, PgTarget, TransactionStatus},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_mssql_extensions::{
    cas::CasHash,
    registry::{
        NativeRegistryEntry, decode_extension_zipped_info, validate_native_registry_inventory,
    },
};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::dropin) enum Epoch {
    Pg(i32),
    Ms([u8; 8]),
}
impl Epoch {
    fn stamp(self) -> Result<[u8; 8]> {
        match self {
            Self::Pg(v) => {
                ensure!(v > 0, "unclassified PostgreSQL registry version");
                Ok((v as u64).to_be_bytes())
            }
            Self::Ms(v) => {
                ensure!(v != [0; 8], "unclassified SQL Server registry version");
                Ok(v)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::dropin) struct RegistryRow {
    pub(in crate::dropin) id: [u8; 16],
    pub(in crate::dropin) name: String,
    pub(in crate::dropin) order: i64,
    pub(in crate::dropin) purpose: i64,
    pub(in crate::dropin) scope: i64,
    pub(in crate::dropin) distributed: bool,
    pub(in crate::dropin) blob: Vec<u8>,
    pub(in crate::dropin) master: String,
    pub(in crate::dropin) update_time: String,
    pub(in crate::dropin) epoch: Epoch,
}
pub(in crate::dropin) type RegistryRows = BTreeMap<[u8; 16], RegistryRow>;

fn check_rows(rows: &RegistryRows, request: &ExtensionUpdateRequest) -> Result<RegistryRow> {
    let mut names = BTreeSet::new();
    let entries = rows
        .values()
        .map(|r| {
            ensure!(
                r.master == L::EMPTY_FILE_MASTER_NODE && r.scope == 1,
                "unclassified extension master or scope"
            );
            ensure!(
                names.insert(r.name.to_lowercase()),
                "ambiguous extension registry name"
            );
            let decoded = decode_extension_zipped_info(&r.blob)?;
            let prior = ibcmd_mssql_extensions::registry::RegistryPropertyUpdate {
                active: Some(decoded.active),
                ..Default::default()
            };
            ibcmd_mssql_extensions::registry::plan_registry_property_update(
                &r.blob,
                r.epoch.stamp()?,
                r.distributed,
                &prior,
            )?;
            Ok(NativeRegistryEntry::from_fields(
                r.id,
                r.name.clone(),
                r.order,
                r.purpose,
                r.scope,
                r.distributed,
                &r.blob,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    validate_native_registry_inventory(&entries)?;
    let selected = rows
        .values()
        .find(|row| row.name == request.name)
        .context("расширение конфигурации не найдено")?
        .clone();
    validate_scope(request, selected.scope)?;
    Ok(selected)
}

fn require_postimage(
    before: &RegistryRows,
    after: &RegistryRows,
    expected: RegistryRow,
) -> Result<()> {
    let mut desired = before.clone();
    ensure!(
        desired.insert(expected.id, expected).is_some(),
        "selected registry preimage disappeared"
    );
    ensure!(
        &desired == after,
        "extension registry postimage differs from the complete typed plan"
    );
    Ok(())
}

pub(in crate::dropin) fn pg_rows(connection: &mut PgConnection) -> Result<RegistryRows> {
    let mut census = None;
    connection.query("SELECT count(*),coalesce(max(octet_length(_extname::text)),0),coalesce(max(octet_length(_extensionzippedinfo)),0),coalesce(max(octet_length(_masternode::text)),0) FROM ONLY public._extensionsinfo",&mut|r|{ensure!(r.len()==4 && census.is_none(),"invalid registry census");census=Some((pg_number(&r,0)?,pg_number(&r,1)?,pg_number(&r,2)?,pg_number(&r,3)?));Ok(())})?;
    let (count, a, b, c) = census.context("missing registry census")?;
    let (count, _) = reserve_entries(count, a, b, c, false)?;
    let mut rows = RegistryRows::new();
    connection.query("SELECT encode(_idrref,'hex'),_extname::text,_extensionorder::bigint,_extensionusepurpose::bigint,_extensionscope::bigint,_usedindistributedinfobase,encode(_extensionzippedinfo,'hex'),_masternode::text,_updatetime::text,_version::bigint FROM ONLY public._extensionsinfo",&mut|r|{
        ensure!(r.len()==10 && rows.len()<count,"registry census differs");
        let id=pg_binary(&r,0)?.try_into().map_err(|_|anyhow::anyhow!("invalid registry ID width"))?;
        let distributed=match pg_text(&r,5)?{"t"=>true,"f"=>false,_=>bail!("invalid distributed flag")};
        let row=RegistryRow{id,name:pg_text(&r,1)?.into(),order:pg_number(&r,2)?,purpose:pg_number(&r,3)?,scope:pg_number(&r,4)?,distributed,blob:pg_binary(&r,6)?,master:pg_text(&r,7)?.into(),update_time:pg_text(&r,8)?.into(),epoch:Epoch::Pg(i32::try_from(pg_number(&r,9)?)?)};
        ensure!(rows.insert(id,row).is_none(),"duplicate registry ID");crate::cancel::check()?;Ok(())
    })?;
    ensure!(rows.len() == count, "registry census differs");
    Ok(rows)
}

pub(in crate::dropin) fn sql_rows(session: &mut dyn SqlSession) -> Result<RegistryRows> {
    let census=session.query_rows("SELECT COUNT_BIG(*),COALESCE(MAX(DATALENGTH(_ExtName)),0),COALESCE(MAX(DATALENGTH(_ExtensionZippedInfo)),0),COALESCE(MAX(DATALENGTH(_MasterNode)),0) FROM dbo._ExtensionsInfo",&[])?;
    let [census] = census.as_slice() else {
        bail!("invalid registry census");
    };
    ensure!(census.values.len() == 4, "invalid registry census width");
    let (count, _) = reserve_entries(
        census.i64(0)?,
        census.i64(1)?,
        census.i64(2)?,
        census.i64(3)?,
        true,
    )?;
    let mut rows = RegistryRows::new();
    session.read_rows("SELECT CONVERT(varbinary(max),_IDRRef),CONVERT(nvarchar(max),_ExtName),CONVERT(bigint,_ExtensionOrder),CONVERT(bigint,_ExtensionUsePurpose),CONVERT(bigint,_ExtensionScope),CONVERT(varbinary(max),_UsedInDistributedInfoBase),CONVERT(varbinary(max),_ExtensionZippedInfo),CONVERT(nvarchar(max),_MasterNode),CONVERT(nvarchar(19),_UpdateTime,126),CONVERT(varbinary(max),_Version) FROM dbo._ExtensionsInfo",&[],&mut|r|{
        ensure!(r.values.len()==10 && rows.len()<count,"registry census differs");
        let id=r.binary(0)?.try_into().context("invalid registry identity width")?;
        let distributed=match r.binary(5)?{[0]=>false,[1]=>true,_=>bail!("invalid distributed flag")};
        let row=RegistryRow{id,name:r.text(1)?.into(),order:r.i64(2)?,purpose:r.i64(3)?,scope:r.i64(4)?,distributed,blob:r.binary(6)?.to_vec(),master:r.text(7)?.into(),update_time:r.text(8)?.into(),epoch:Epoch::Ms(r.binary(9)?.try_into().context("invalid registry version width")?)};
        ensure!(rows.insert(id,row).is_none(),"duplicate registry ID");crate::cancel::check()?;Ok(())
    })?;
    ensure!(rows.len() == count, "registry census differs");
    Ok(rows)
}

// All identifiers below are fixed core relations, not input from the CLI or
// the registry. Protect reads from concurrent DDL and row-level filtering.
pub(in crate::dropin) const PG_RELATIONS: &str = "'public._extensionsinfo'::regclass,'public._extensionsinfongs'::regclass,'public._extensionsrestruct'::regclass,'public._extensionsrestructngs'::regclass,'public.configcas'::regclass,'public.configcassave'::regclass,'public.configsave'::regclass,'public.config'::regclass,'public.params'::regclass,'public.schemastorage'::regclass,'public.dbschema'::regclass,'public._yearoffset'::regclass";

fn pg_bool(connection: &mut PgConnection, sql: &str) -> Result<bool> {
    let mut value = None;
    connection.query(sql, &mut |r| {
        ensure!(
            value.is_none() && r.len() == 1,
            "invalid PostgreSQL scalar proof"
        );
        value = Some(pg_text(&r, 0)? == "t");
        Ok(())
    })?;
    value.context("missing PostgreSQL scalar proof")
}

pub(in crate::dropin) fn protect_pg(connection: &mut PgConnection, write: bool) -> Result<()> {
    connection.query("SET LOCAL search_path=pg_catalog,public; SET LOCAL row_security=off; SET LOCAL DateStyle='ISO,YMD'",&mut |_|Ok(()))?;
    let lock = if write {
        "ACCESS EXCLUSIVE"
    } else {
        "ACCESS SHARE"
    };
    connection.query(&format!("LOCK TABLE public._extensionsinfo,public._extensionsinfongs,public._extensionsrestruct,public._extensionsrestructngs,public.configcas,public.configcassave,public.configsave,public.config,public.params,public.schemastorage,public.dbschema,public._yearoffset IN {lock} MODE NOWAIT"),&mut |_|Ok(()))?;
    protect_pg_after_locks(connection)
}

fn protect_pg_after_locks(connection: &mut PgConnection) -> Result<()> {
    ensure!(
        pg_bool(
            connection,
            &format!(
                "SELECT count(*)=12 AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_inherits WHERE inhparent IN ({PG_RELATIONS}) OR inhrelid IN ({PG_RELATIONS})) FROM pg_catalog.pg_class WHERE oid IN ({PG_RELATIONS}) AND relkind='r' AND NOT relrowsecurity AND NOT relforcerowsecurity"
            )
        )?,
        "unclassified PostgreSQL extension update relation layout"
    );
    ensure!(
        pg_bool(
            connection,
            "SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_trigger WHERE tgrelid='public._extensionsinfo'::regclass AND tgenabled<>'D') AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_rewrite WHERE ev_class='public._extensionsinfo'::regclass)"
        )?,
        "unclassified PostgreSQL registry trigger or rewrite rule"
    );
    postgres_layout(connection)?;
    Ok(())
}

pub(in crate::dropin) fn pg_stage_locks(write: bool) -> Vec<&'static str> {
    if write {
        vec![
            "LOCK TABLE ONLY public._extensionsinfo,ONLY public._extensionsinfongs,ONLY public._extensionsrestruct,ONLY public._extensionsrestructngs,ONLY public.configcas,ONLY public.configsave,ONLY public.config,ONLY public.params,ONLY public.schemastorage,ONLY public.dbschema,ONLY public._yearoffset IN SHARE MODE NOWAIT",
            "LOCK TABLE ONLY public.configcassave IN ACCESS EXCLUSIVE MODE NOWAIT",
        ]
    } else {
        vec![
            "LOCK TABLE ONLY public._extensionsinfo,ONLY public._extensionsinfongs,ONLY public._extensionsrestruct,ONLY public._extensionsrestructngs,ONLY public.configcas,ONLY public.configcassave,ONLY public.configsave,ONLY public.config,ONLY public.params,ONLY public.schemastorage,ONLY public.dbschema,ONLY public._yearoffset IN ACCESS SHARE MODE NOWAIT",
        ]
    }
}

pub(in crate::dropin) fn protect_pg_stage(
    connection: &mut PgConnection,
    write: bool,
) -> Result<()> {
    use crate::dropin::extension_query::require_pg_snapshot;
    use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as S;
    require_pg_snapshot(connection)?;
    let tags = connection.query_with_tags(
        "SET LOCAL search_path=pg_catalog,public; SET LOCAL DateStyle='ISO,YMD'",
        &mut |_| Ok(()),
    )?;
    ensure!(
        tags == ["SET", "SET"],
        "PostgreSQL stage session settings not confirmed"
    );
    require_pg_snapshot(connection)?;
    for lock in pg_stage_locks(write) {
        let tags = connection.query_with_tags(lock, &mut |_| Ok(()))?;
        ensure!(
            tags == ["LOCK TABLE"],
            "PostgreSQL stage lock not confirmed"
        );
        require_pg_snapshot(connection)?;
    }
    protect_pg_after_locks(connection)?;
    ensure!(
        pg_bool(
            connection,
            "SELECT NOT EXISTS(SELECT 1 FROM pg_catalog.pg_trigger WHERE tgrelid='public.configcassave'::regclass AND tgenabled<>'D') AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_rewrite WHERE ev_class='public.configcassave'::regclass) AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_class WHERE oid='public.configcassave'::regclass AND relpersistence<>'p')"
        )?,
        "unclassified PostgreSQL stage trigger, rewrite rule or persistence"
    );
    ensure!(
        pg_bool(
            connection,
            &format!(
                "SELECT count(*)=1 AND COALESCE(bool_and(c.relname='{}' AND am.amname='btree' AND i.indisprimary AND i.indisunique AND i.indisvalid AND i.indisready AND i.indislive AND i.indimmediate AND i.indnkeyatts=2 AND i.indnatts=2 AND i.indpred IS NULL AND i.indexprs IS NULL AND i.indoption::text='0 0' AND pg_catalog.pg_get_indexdef(i.indexrelid,1,true)='{}' AND pg_catalog.pg_get_indexdef(i.indexrelid,2,true)='{}'),false) AND (SELECT count(*) FROM pg_catalog.pg_constraint WHERE conrelid='public.configcassave'::regclass AND contype='p')=1 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_constraint WHERE conrelid='public.configcassave'::regclass AND contype NOT IN ('p','n')) AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_attrdef WHERE adrelid='public.configcassave'::regclass) FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class c ON c.oid=i.indexrelid JOIN pg_catalog.pg_am am ON am.oid=c.relam WHERE i.indrelid='public.configcassave'::regclass",
                S::POSTGRES_STAGE_PRIMARY_KEY,
                S::POSTGRES_STAGE_KEY_COLUMNS[0],
                S::POSTGRES_STAGE_KEY_COLUMNS[1]
            )
        )?,
        "unclassified PostgreSQL stage key or constraints"
    );
    require_pg_snapshot(connection)
}

pub(in crate::dropin) fn pg_settled(connection: &mut PgConnection) -> Result<()> {
    pg_settled_stage_evidence(connection, true).map(|_| ())
}

/// Current schema bytes with the same settled main/NGS/offset checks. The
/// staging writer proves its newly inserted stage separately before commit.
pub(in crate::dropin) fn pg_settled_stage_evidence(
    connection: &mut PgConnection,
    empty_stage: bool,
) -> Result<Vec<u8>> {
    ensure!(
        pg_bool(
            connection,
            if empty_stage {
                "SELECT NOT EXISTS(SELECT 1 FROM ONLY public._extensionsinfongs) AND NOT EXISTS(SELECT 1 FROM ONLY public._extensionsrestruct) AND NOT EXISTS(SELECT 1 FROM ONLY public._extensionsrestructngs) AND NOT EXISTS(SELECT 1 FROM ONLY public.configcassave) AND NOT EXISTS(SELECT 1 FROM ONLY public.configsave) AND NOT EXISTS(SELECT 1 FROM ONLY public.config WHERE lower(filename::text)='dynamicallyupdated') AND NOT EXISTS(SELECT 1 FROM ONLY public.params WHERE lower(filename::text)='dynamicallyupdated') AND NOT EXISTS(SELECT 1 FROM ONLY public._yearoffset)"
            } else {
                "SELECT NOT EXISTS(SELECT 1 FROM ONLY public._extensionsinfongs) AND NOT EXISTS(SELECT 1 FROM ONLY public._extensionsrestruct) AND NOT EXISTS(SELECT 1 FROM ONLY public._extensionsrestructngs) AND NOT EXISTS(SELECT 1 FROM ONLY public.configsave) AND NOT EXISTS(SELECT 1 FROM ONLY public.config WHERE lower(filename::text)='dynamicallyupdated') AND NOT EXISTS(SELECT 1 FROM ONLY public.params WHERE lower(filename::text)='dynamicallyupdated') AND NOT EXISTS(SELECT 1 FROM ONLY public._yearoffset)"
            }
        )?,
        "unclassified pending extension/main generation or PostgreSQL date offset"
    );
    let mut rows = Vec::new();
    connection.query("SELECT schemaid::bigint,status::bigint,encode(currentschema,'hex'),encode(newgencreated,'hex'),encode(newgendropped,'hex') FROM ONLY public.schemastorage",&mut|r|{ensure!(r.len()==5,"invalid schema state width");rows.push((pg_number(&r,0)?,pg_number(&r,1)?,pg_binary(&r,2)?,pg_binary(&r,3)?,pg_binary(&r,4)?));Ok(())})?;
    let [(id, status, current, created, dropped)] = rows.as_slice() else {
        bail!("unclassified schema generation count");
    };
    ensure!(
        *id == 0
            && *status == crate::restructure::storage::STATUS_IDLE
            && created == crate::restructure::storage::EMPTY_GENERATION
            && dropped == crate::restructure::storage::EMPTY_GENERATION,
        "unfinished PostgreSQL schema generation"
    );
    let mut schemas = Vec::new();
    connection.query(
        "SELECT encode(serializeddata,'hex') FROM ONLY public.dbschema",
        &mut |r| {
            ensure!(r.len() == 1, "invalid DBSchema width");
            schemas.push(pg_binary(&r, 0)?);
            Ok(())
        },
    )?;
    ensure!(
        schemas.as_slice() == [current.clone()],
        "PostgreSQL DBSchema differs from current generation"
    );
    crate::restructure::schema::DbSchema::parse(current)
        .context("invalid PostgreSQL schema generation")?;
    Ok(current.clone())
}

pub(in crate::dropin) fn pg_cas(
    connection: &mut PgConnection,
    hash: CasHash,
) -> Result<Vec<CasPart>> {
    let mut rows = Vec::new();
    // The literal is generated by the fixed-width CasHash type.
    connection.query(&format!("SELECT filename::text,partno::bigint,datasize::bigint,attributes::bigint,encode(binarydata,'hex') FROM ONLY public.configcas WHERE filename='{}' ORDER BY partno",hash.to_hex()),&mut|r|{crate::cancel::check()?;ensure!(r.len()==5,"invalid CAS row width");rows.try_reserve(1)?;rows.push(CasPart{name:pg_text(&r,0)?.into(),part:u32::try_from(pg_number(&r,1)?)?,size:u64::try_from(pg_number(&r,2)?)?,attributes:u32::try_from(pg_number(&r,3)?)?,bytes:pg_binary(&r,4)?});Ok(())})?;
    Ok(rows)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn pg_change(connection: &mut PgConnection, request: &ExtensionUpdateRequest) -> Result<()> {
    protect_pg(connection, true)?;
    pg_settled(connection)?;
    let before = pg_rows(connection)?;
    let mut selected = check_rows(&before, request)?;
    let outcome = plan(
        request,
        &selected.blob,
        selected.epoch.stamp()?,
        selected.distributed,
    )?;
    verify_cas_graph(&selected.blob, |hash| pg_cas(connection, hash))?;
    if !outcome.changed {
        return Ok(());
    }
    let Epoch::Pg(previous) = selected.epoch else {
        bail!("invalid PostgreSQL registry epoch");
    };
    let next = previous
        .checked_add(1)
        .context("PostgreSQL registry epoch overflow")?;
    let flag = if outcome.used_in_distributed_infobase {
        "true"
    } else {
        "false"
    };
    // Only generated hex bytes, known bool and checked integers are rendered.
    let sql = format!(
        "UPDATE ONLY public._extensionsinfo SET _extensionzippedinfo=decode('{}','hex'),_usedindistributedinfobase={flag},_updatetime=TIMESTAMP '0001-01-01 00:00:00',_version={next} WHERE _idrref=decode('{}','hex') AND _version={previous}",
        hex(&outcome.zipped_info),
        hex(&selected.id)
    );
    crate::cancel::check()?;
    let tags =
        connection.query_with_tags(&sql, &mut |_| bail!("unexpected PostgreSQL update result"))?;
    ensure!(
        tags == ["UPDATE 1"],
        "PostgreSQL update did not affect exactly one row"
    );
    selected.blob = outcome.zipped_info;
    selected.distributed = outcome.used_in_distributed_infobase;
    selected.update_time = "0001-01-01 00:00:00".into();
    selected.epoch = Epoch::Pg(next);
    require_postimage(&before, &pg_rows(connection)?, selected)?;
    pg_settled(connection)?;
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn postgres(target: &PgTarget, request: &ExtensionUpdateRequest) -> Result<()> {
    PgClient::new(target.clone()).with_session(|connection| {
        let tags =
            connection.query_with_tags("BEGIN ISOLATION LEVEL REPEATABLE READ", &mut |_| Ok(()))?;
        ensure!(
            tags == ["BEGIN"]
                && connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL did not enter the extension update transaction"
        );
        if let Err(error) = pg_change(connection, request).and_then(|_| Ok(crate::cancel::check()?))
        {
            let rollback = connection.query_with_tags("ROLLBACK", &mut |_| Ok(()));
            if rollback.is_ok_and(|tags| tags == ["ROLLBACK"])
                && connection.transaction_status() == Some(TransactionStatus::Idle)
            {
                return Err(error.context("PostgreSQL extension update rolled back"));
            }
            return Err(
                error.context("PostgreSQL extension update rollback could not be confirmed")
            );
        }
        ensure!(
            connection.transaction_status() == Some(TransactionStatus::InTransaction),
            "PostgreSQL extension update lost its held transaction"
        );
        let tags = connection
            .query_with_tags("COMMIT", &mut |_| Ok(()))
            .context("PostgreSQL extension update COMMIT outcome is unknown")?;
        ensure!(
            tags == ["COMMIT"] && connection.transaction_status() == Some(TransactionStatus::Idle),
            "PostgreSQL did not confirm extension update COMMIT"
        );
        Ok(())
    })
}

pub(in crate::dropin) const MSSQL_RELATIONS: [&str; 12] = [
    "_ExtensionsInfo",
    "_ExtensionsInfoNGS",
    "_ExtensionsRestruct",
    "_ExtensionsRestructNGS",
    "ConfigCAS",
    "ConfigCASSave",
    "ConfigSave",
    "Config",
    "Params",
    "SchemaStorage",
    "DBSchema",
    "_YearOffset",
];

pub(in crate::dropin) fn mssql_work(database: &str, write: bool) -> Result<String> {
    mssql_work_for(database, write.then_some("_ExtensionsInfo"))
}

pub(in crate::dropin) fn mssql_stage_work(database: &str, write: bool) -> Result<String> {
    use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as S;
    use std::fmt::Write as _;
    let mut work = mssql_work_for(database, write.then_some("ConfigCASSave"))?;
    work.push_str("IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo.ConfigCASSave') AND is_disabled=0) OR EXISTS(SELECT 1 FROM sys.tables WHERE object_id=OBJECT_ID(N'dbo.ConfigCASSave') AND (temporal_type<>0 OR is_memory_optimized=1)) THROW 57365,'unclassified extension stage trigger or table kind',1;\n");
    writeln!(work,"IF (SELECT COUNT_BIG(*) FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.ConfigCASSave') AND index_id>0)<>1 OR NOT EXISTS(SELECT 1 FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.ConfigCASSave') AND index_id=1 AND name=N'{}' AND type=1 AND is_unique=1 AND is_primary_key=1 AND is_disabled=0 AND is_hypothetical=0 AND has_filter=0) OR (SELECT COUNT_BIG(*) FROM sys.index_columns WHERE object_id=OBJECT_ID(N'dbo.ConfigCASSave') AND index_id=1)<>2 OR NOT EXISTS(SELECT 1 FROM sys.index_columns i JOIN sys.columns c ON c.object_id=i.object_id AND c.column_id=i.column_id WHERE i.object_id=OBJECT_ID(N'dbo.ConfigCASSave') AND i.index_id=1 AND i.key_ordinal=1 AND i.is_descending_key=0 AND i.is_included_column=0 AND c.name=N'{}') OR NOT EXISTS(SELECT 1 FROM sys.index_columns i JOIN sys.columns c ON c.object_id=i.object_id AND c.column_id=i.column_id WHERE i.object_id=OBJECT_ID(N'dbo.ConfigCASSave') AND i.index_id=1 AND i.key_ordinal=2 AND i.is_descending_key=0 AND i.is_included_column=0 AND c.name=N'{}') OR EXISTS(SELECT 1 FROM sys.objects WHERE parent_object_id=OBJECT_ID(N'dbo.ConfigCASSave') AND type<>'PK') THROW 57366,'unclassified extension stage key or constraints',1;",S::MSSQL_STAGE_PRIMARY_KEY,S::MSSQL_STAGE_KEY_COLUMNS[0],S::MSSQL_STAGE_KEY_COLUMNS[1]).unwrap();
    Ok(work)
}

fn mssql_work_for(database: &str, write_table: Option<&'static str>) -> Result<String> {
    let database = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    use std::fmt::Write as _;
    let mut work = format!(
        "USE {database}; SET XACT_ABORT ON; SET NOCOUNT ON; SET LOCK_TIMEOUT 0; BEGIN TRANSACTION;\nIF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') AND ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)<>1) THROW 57361,'extension update requires full metadata visibility',1;\nDECLARE @touch bigint;\n"
    );
    for name in MSSQL_RELATIONS {
        writeln!(work,"IF OBJECT_ID(N'dbo.{name}',N'U') IS NULL THROW 57362,'missing ordinary extension update relation',1;").unwrap();
        let lock = if write_table == Some(name) {
            "TABLOCKX"
        } else {
            "TABLOCK"
        };
        writeln!(
            work,
            "SELECT TOP (1) @touch=1 FROM dbo.[{name}] WITH ({lock},HOLDLOCK);"
        )
        .unwrap();
    }
    let ids = MSSQL_RELATIONS
        .iter()
        .map(|name| format!("OBJECT_ID(N''dbo.{name}'')"))
        .collect::<Vec<_>>()
        .join(",");
    writeln!(work,"IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL EXEC(N'IF EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.security_policies s ON s.object_id=p.object_id WHERE s.is_enabled=1 AND p.target_object_id IN ({ids})) THROW 57363,''unclassified extension update row-level security'',1;');").unwrap();
    work.push_str("IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo._ExtensionsInfo') AND is_disabled=0) THROW 57364,'unclassified extension registry trigger',1;\n");
    Ok(work)
}

pub(in crate::dropin) fn ms_settled(session: &mut dyn SqlSession) -> Result<i64> {
    ms_settled_stage_evidence(session, true).map(|(offset, _)| offset)
}

pub(in crate::dropin) fn ms_settled_stage_evidence(
    session: &mut dyn SqlSession,
    empty_stage: bool,
) -> Result<(i64, Vec<u8>)> {
    let rows=session.query_rows(if empty_stage { "SELECT CONVERT(bigint,CASE WHEN NOT EXISTS(SELECT 1 FROM dbo._ExtensionsInfoNGS) AND NOT EXISTS(SELECT 1 FROM dbo._ExtensionsRestruct) AND NOT EXISTS(SELECT 1 FROM dbo._ExtensionsRestructNGS) AND NOT EXISTS(SELECT 1 FROM dbo.ConfigCASSave) AND NOT EXISTS(SELECT 1 FROM dbo.ConfigSave) AND NOT EXISTS(SELECT 1 FROM dbo.Config WHERE LOWER(FileName)=N'dynamicallyupdated') AND NOT EXISTS(SELECT 1 FROM dbo.Params WHERE LOWER(FileName)=N'dynamicallyupdated') THEN 1 ELSE 0 END)" } else { "SELECT CONVERT(bigint,CASE WHEN NOT EXISTS(SELECT 1 FROM dbo._ExtensionsInfoNGS) AND NOT EXISTS(SELECT 1 FROM dbo._ExtensionsRestruct) AND NOT EXISTS(SELECT 1 FROM dbo._ExtensionsRestructNGS) AND NOT EXISTS(SELECT 1 FROM dbo.ConfigSave) AND NOT EXISTS(SELECT 1 FROM dbo.Config WHERE LOWER(FileName)=N'dynamicallyupdated') AND NOT EXISTS(SELECT 1 FROM dbo.Params WHERE LOWER(FileName)=N'dynamicallyupdated') THEN 1 ELSE 0 END)" },&[])?;
    ensure!(
        rows.len() == 1 && rows[0].values.len() == 1 && rows[0].i64(0)? == 1,
        "unclassified pending extension or main generation"
    );
    let schema=session.query_rows("SELECT CONVERT(bigint,SchemaID),CONVERT(bigint,Status),CONVERT(varbinary(max),CurrentSchema),CONVERT(varbinary(max),NewGenCreated),CONVERT(varbinary(max),NewGenDropped) FROM dbo.SchemaStorage",&[])?;
    let [state] = schema.as_slice() else {
        bail!("unclassified schema generation count");
    };
    ensure!(
        state.values.len() == 5
            && state.i64(0)? == 0
            && state.i64(1)? == crate::restructure::storage::STATUS_IDLE
            && state.binary(3)? == crate::restructure::storage::EMPTY_GENERATION
            && state.binary(4)? == crate::restructure::storage::EMPTY_GENERATION,
        "unfinished SQL Server schema generation"
    );
    let schema = session.query_rows(
        "SELECT CONVERT(varbinary(max),SerializedData) FROM dbo.DBSchema",
        &[],
    )?;
    ensure!(
        schema.len() == 1
            && schema[0].values.len() == 1
            && schema[0].binary(0)? == state.binary(2)?,
        "SQL Server DBSchema differs from main generation"
    );
    crate::restructure::schema::DbSchema::parse(state.binary(2)?)
        .context("invalid SQL Server schema generation")?;
    let offsets = session.query_rows("SELECT CONVERT(bigint,Offset) FROM dbo._YearOffset", &[])?;
    let [offset] = offsets.as_slice() else {
        bail!("missing or ambiguous SQL Server YearOffset");
    };
    ensure!(offset.values.len() == 1, "invalid SQL Server YearOffset");
    let offset = offset.i64(0)?;
    ensure!(
        matches!(offset, 0 | 2000),
        "unclassified SQL Server registry date offset"
    );
    Ok((offset, state.binary(2)?.to_vec()))
}

pub(in crate::dropin) fn ms_cas(
    session: &mut dyn SqlSession,
    hash: CasHash,
) -> Result<Vec<CasPart>> {
    let mut rows = Vec::new();
    let name = hash.to_hex();
    session.read_rows("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(bigint,Attributes),CONVERT(varbinary(max),BinaryData) FROM dbo.ConfigCAS WHERE FileName=@P1 ORDER BY PartNo",&[SqlParam::Text(&name)],&mut|r|{
        crate::cancel::check()?;
        ensure!(r.values.len()==5,"invalid CAS row width");
        let source=r.binary(4)?;
        let mut bytes=Vec::new();
        bytes.try_reserve_exact(source.len())?;
        bytes.extend_from_slice(source);
        rows.try_reserve(1)?;
        rows.push(CasPart{name:r.text(0)?.into(),part:u32::try_from(r.i64(1)?)?,size:u64::try_from(r.i64(2)?)?,attributes:u32::try_from(r.i64(3)?)?,bytes});Ok(())})?;
    Ok(rows)
}

fn ms_change(session: &mut dyn SqlSession, request: &ExtensionUpdateRequest) -> Result<()> {
    mssql_layout(session)?;
    let offset = ms_settled(session)?;
    let before = sql_rows(session)?;
    let mut selected = check_rows(&before, request)?;
    let outcome = plan(
        request,
        &selected.blob,
        selected.epoch.stamp()?,
        selected.distributed,
    )?;
    verify_cas_graph(&selected.blob, |hash| ms_cas(session, hash))?;
    if !outcome.changed {
        return Ok(());
    }
    let Epoch::Ms(previous) = selected.epoch else {
        bail!("invalid SQL Server registry epoch");
    };
    let zero_date = format!("{:04}-01-01T00:00:00", offset + 1);
    crate::cancel::check()?;
    let returned=session.query_rows("UPDATE dbo._ExtensionsInfo SET _ExtensionZippedInfo=@P3,_UsedInDistributedInfoBase=CONVERT(binary(1),@P4),_UpdateTime=CONVERT(datetime2(0),@P5,126) OUTPUT CONVERT(varbinary(max),inserted._Version) WHERE _IDRRef=@P1 AND _Version=@P2",&[SqlParam::Binary(&selected.id),SqlParam::Binary(&previous),SqlParam::Binary(&outcome.zipped_info),SqlParam::U8(u8::from(outcome.used_in_distributed_infobase)),SqlParam::Text(&zero_date)])?;
    let [receipt] = returned.as_slice() else {
        bail!("SQL Server update did not affect exactly one row");
    };
    ensure!(
        receipt.values.len() == 1,
        "invalid SQL Server update receipt"
    );
    let next: [u8; 8] = receipt
        .binary(0)?
        .try_into()
        .context("invalid returned SQL Server rowversion")?;
    ensure!(
        next > previous,
        "SQL Server registry rowversion did not advance"
    );
    selected.blob = outcome.zipped_info;
    selected.distributed = outcome.used_in_distributed_infobase;
    selected.update_time = zero_date;
    selected.epoch = Epoch::Ms(next);
    require_postimage(&before, &sql_rows(session)?, selected)?;
    ensure!(
        ms_settled(session)? == offset,
        "SQL Server date offset changed during mutation"
    );
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn mssql(sql: &SqlExec, database: &str, request: &ExtensionUpdateRequest) -> Result<()> {
    let client = sql
        .client()
        .context("extension update requires the built-in SQL Server client")?;
    client.run_script_with_precommit(
        &mssql_work(database, true)?,
        ScriptVariables::Refuse,
        &mut |session| ms_change(session, request),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
