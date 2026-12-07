//! Registry-only held SQL transition: compare all rows before committing.
use super::{ExtensionUpdateRequest, Version, plan, select, verify_archive};
use crate::{
    dropin::{
        extension_query::{
            mssql_layout, pg_binary, pg_number, pg_text, postgres_layout, reserve_entries,
        },
        extension_save::{
            read_archive,
            sql::{
                mssql_layout as mssql_cas_layout, mssql_parts, mssql_settled, pg_layout, pg_parts,
                pg_settled,
            },
        },
        generation_id::protect_mssql_extension_write,
    },
    mssql_dump::{
        PostgresExtensionPropertyWriter, PostgresMetadataReader, cas::CasHash,
        mutate_postgres_active_extension,
    },
    mssql_extensions::{inventory::NativeRegistryEntry, update::require_registry_epoch},
    sql::{ScriptVariables, SqlExec, SqlParam, SqlSession, postgres::PgTarget},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
use std::collections::BTreeMap;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::dropin) enum Epoch {
    Pg(i32),
    Ms([u8; 8]),
}
impl Epoch {
    pub(in crate::dropin) fn stamp(self) -> Result<[u8; 8]> {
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
    pub id: [u8; 16],
    pub name: String,
    pub order: i64,
    pub purpose: i64,
    pub scope: i64,
    pub distributed: bool,
    pub blob: Vec<u8>,
    pub master: String,
    pub update_time: String,
    pub epoch: Epoch,
}
pub(in crate::dropin) type RegistryRows = BTreeMap<[u8; 16], RegistryRow>;

fn check_rows(
    rows: &RegistryRows,
    request: &ExtensionUpdateRequest,
) -> Result<(RegistryRow, CasHash)> {
    let entries = rows
        .values()
        .map(|r| {
            crate::cancel::check()?;
            ensure!(
                r.master == L::EMPTY_FILE_MASTER_NODE,
                "unclassified extension master node"
            );
            require_registry_epoch(&r.blob, r.epoch.stamp()?)?;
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
    let root = select(&entries, &request.name)?;
    let selected = rows
        .values()
        .find(|r| r.name == request.name)
        .context("selected registry preimage missing")?
        .clone();
    Ok((selected, root))
}

pub(in crate::dropin) fn require_postimage(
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

pub(in crate::dropin) fn pg_rows(
    connection: &mut PostgresMetadataReader<'_>,
) -> Result<RegistryRows> {
    let mut census = None;
    connection.select("SELECT count(*),coalesce(max(octet_length(_extname::text)),0),coalesce(max(octet_length(_extensionzippedinfo)),0),coalesce(max(octet_length(_masternode::text)),0) FROM ONLY public._extensionsinfo",&mut|r|{ensure!(r.len()==4 && census.is_none(),"invalid registry census");census=Some((pg_number(&r,0)?,pg_number(&r,1)?,pg_number(&r,2)?,pg_number(&r,3)?));Ok(())})?;
    let (count, a, b, c) = census.context("missing registry census")?;
    let (count, _) = reserve_entries(count, a, b, c, false)?;
    let mut rows = RegistryRows::new();
    connection.select("SELECT encode(_idrref,'hex'),_extname::text,_extensionorder::bigint,_extensionusepurpose::bigint,_extensionscope::bigint,_usedindistributedinfobase,encode(_extensionzippedinfo,'hex'),_masternode::text,_updatetime::text,_version::bigint FROM ONLY public._extensionsinfo",&mut|r|{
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
    let census=session.query_rows("SELECT COUNT_BIG(*),COALESCE(MAX(DATALENGTH(_ExtName)),0),COALESCE(MAX(DATALENGTH(_ExtensionZippedInfo)),0),COALESCE(MAX(DATALENGTH(_MasterNode)),0) FROM dbo._ExtensionsInfo OPTION (EXPAND VIEWS)",&[])?;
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
    session.read_rows("SELECT CONVERT(varbinary(max),_IDRRef),CONVERT(nvarchar(max),_ExtName),CONVERT(bigint,_ExtensionOrder),CONVERT(bigint,_ExtensionUsePurpose),CONVERT(bigint,_ExtensionScope),CONVERT(varbinary(max),_UsedInDistributedInfoBase),CONVERT(varbinary(max),_ExtensionZippedInfo),CONVERT(nvarchar(max),_MasterNode),CONVERT(nvarchar(19),_UpdateTime,126),CONVERT(varbinary(max),_Version) FROM dbo._ExtensionsInfo OPTION (EXPAND VIEWS)",&[],&mut|r|{
        ensure!(r.values.len()==10 && rows.len()<count,"registry census differs");
        let id=r.binary(0)?.try_into().context("invalid registry identity width")?;
        let distributed=match r.binary(5)?{[0]=>false,[1]=>true,_=>bail!("invalid distributed flag")};
        let row=RegistryRow{id,name:r.text(1)?.into(),order:r.i64(2)?,purpose:r.i64(3)?,scope:r.i64(4)?,distributed,blob:r.binary(6)?.to_vec(),master:r.text(7)?.into(),update_time:r.text(8)?.into(),epoch:Epoch::Ms(r.binary(9)?.try_into().context("invalid registry version width")?)};
        ensure!(rows.insert(id,row).is_none(),"duplicate registry ID");crate::cancel::check()?;Ok(())
    })?;
    ensure!(rows.len() == count, "registry census differs");
    Ok(rows)
}

fn pg_change(
    writer: &mut PostgresExtensionPropertyWriter<'_>,
    request: &ExtensionUpdateRequest,
    requested: Option<Version>,
) -> Result<()> {
    let (before, mut selected, outcome) = {
        let mut reader = writer.reader()?;
        postgres_layout(&mut reader)?;
        pg_layout(&mut reader)?;
        pg_settled(&mut reader)?;
        let before = pg_rows(&mut reader)?;
        let (selected, root) = check_rows(&before, request)?;
        let outcome = plan(
            request,
            &selected.blob,
            selected.epoch.stamp()?,
            selected.distributed,
        )?;
        verify_archive(&read_archive(root, requested, |hashes| {
            hashes
                .iter()
                .map(|&hash| Ok((hash, pg_parts(&mut reader, hash)?)))
                .collect()
        })?)?;
        (before, selected, outcome)
    };
    if !outcome.changed {
        return Ok(());
    }
    let Epoch::Pg(previous) = selected.epoch else {
        bail!("invalid PostgreSQL registry epoch")
    };
    let next = previous
        .checked_add(1)
        .context("PostgreSQL registry epoch overflow")?;
    writer.update_selected(
        selected.id,
        previous,
        &outcome.zipped_info,
        outcome.used_in_distributed_infobase,
    )?;
    selected.blob = outcome.zipped_info;
    selected.distributed = outcome.used_in_distributed_infobase;
    selected.update_time = "0001-01-01 00:00:00".into();
    selected.epoch = Epoch::Pg(next);
    let mut reader = writer.reader()?;
    require_postimage(&before, &pg_rows(&mut reader)?, selected)?;
    pg_settled(&mut reader)?;
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn postgres(
    target: &PgTarget,
    request: &ExtensionUpdateRequest,
    requested: Option<Version>,
) -> Result<()> {
    mutate_postgres_active_extension(target, |writer| pg_change(writer, request, requested))
}

fn ms_offset(session: &mut dyn SqlSession, counts: &BTreeMap<&'static str, u64>) -> Result<i64> {
    ensure!(
        counts.get("_YearOffset") == Some(&1),
        "missing or ambiguous SQL Server YearOffset"
    );
    let values = session.query_rows(
        "SELECT CONVERT(bigint,Offset) FROM dbo._YearOffset OPTION (EXPAND VIEWS)",
        &[],
    )?;
    let [row] = values.as_slice() else {
        bail!("missing or ambiguous SQL Server date offset");
    };
    ensure!(row.values.len() == 1, "invalid SQL Server date offset");
    let value = row.i64(0)?;
    ensure!(
        (0..=4000).contains(&value),
        "unclassified SQL Server date offset"
    );
    Ok(value)
}

fn ms_change(
    session: &mut dyn SqlSession,
    database: &str,
    request: &ExtensionUpdateRequest,
    requested: Option<Version>,
) -> Result<()> {
    let counts = protect_mssql_extension_write(session, database)?;
    mssql_layout(session)?;
    mssql_cas_layout(session)?;
    mssql_settled(session, &counts)?;
    let offset = ms_offset(session, &counts)?;
    let before = sql_rows(session)?;
    ensure!(
        u64::try_from(before.len())? == counts["_ExtensionsInfo"],
        "registry differs from locked census"
    );
    let (mut selected, root) = check_rows(&before, request)?;
    let outcome = plan(
        request,
        &selected.blob,
        selected.epoch.stamp()?,
        selected.distributed,
    )?;
    verify_archive(&read_archive(root, requested, |hashes| {
        hashes
            .iter()
            .map(|&hash| Ok((hash, mssql_parts(session, hash, counts["ConfigCAS"])?)))
            .collect()
    })?)?;
    if !outcome.changed {
        return Ok(());
    }
    let Epoch::Ms(previous) = selected.epoch else {
        bail!("invalid SQL Server registry epoch")
    };
    let zero_date = format!("{:04}-01-01T00:00:00", offset + 1);
    crate::cancel::check()?;
    let returned=session.query_rows("UPDATE dbo._ExtensionsInfo SET _ExtensionZippedInfo=@P3,_UsedInDistributedInfoBase=CONVERT(binary(1),@P4),_UpdateTime=CONVERT(datetime2(0),@P5,126) OUTPUT CONVERT(varbinary(max),inserted._Version) WHERE _IDRRef=@P1 AND _Version=@P2",
        &[SqlParam::Binary(&selected.id),SqlParam::Binary(&previous),SqlParam::Binary(&outcome.zipped_info),SqlParam::U8(u8::from(outcome.used_in_distributed_infobase)),SqlParam::Text(&zero_date)])?;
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
    mssql_settled(session, &counts)?;
    ensure!(
        ms_offset(session, &counts)? == offset,
        "SQL Server date offset changed during mutation"
    );
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn mssql(
    sql: &SqlExec,
    database: &str,
    request: &ExtensionUpdateRequest,
    requested: Option<Version>,
) -> Result<()> {
    let client = sql
        .client()
        .context("extension update requires own built-in MSSQL client")?;
    let quoted = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    let work = format!(
        "USE {quoted}; SET XACT_ABORT ON; SET NOCOUNT ON; SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; SET LOCK_TIMEOUT 0; BEGIN TRANSACTION;"
    );
    client.run_script_with_precommit_guarded(
        &work,
        ScriptVariables::Refuse,
        &mut || crate::cancel::check().map_err(Into::into),
        &mut |session| ms_change(session, database, request, requested),
    )?;
    Ok(())
}
