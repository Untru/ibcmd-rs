//! Held-transaction SQL deletion of one verified ordinary local extension.
use super::{Version, require_no_owned_storage_params, select_for_delete};
use crate::{
    dropin::{
        extension_query::{mssql_layout, pg_binary, pg_number, pg_text, postgres_layout},
        extension_save::{
            read_archive,
            sql::{
                mssql_layout as mssql_cas_layout, mssql_parts, mssql_settled_for_activation,
                pg_layout, pg_parts, pg_settled_for_activation,
            },
        },
        extension_update::{
            sql::{Epoch, RegistryRow, RegistryRows, pg_rows, sql_rows},
            verify_archive,
        },
        generation_id::protect_mssql_extension_write,
    },
    mssql_dump::{
        PostgresExtensionPropertyWriter, PostgresMetadataReader, cas::CasHash,
        mutate_postgres_active_extension,
    },
    mssql_extension_stage::extension_namespace_prefix,
    mssql_extensions::{inventory::NativeRegistryEntry, update::require_registry_epoch},
    sql::{ScriptVariables, SqlExec, SqlParam, SqlSession, postgres::PgTarget},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
use ibcmd_schema::extension_schema::ExtensionScheduledJobsLayout as JobLayout;

fn check_rows(rows: &RegistryRows, name: &str) -> Result<(RegistryRow, Option<CasHash>)> {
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
    let active_root = select_for_delete(&entries, name)?;
    let selected = rows
        .values()
        .find(|r| r.name == name)
        .context("selected registry preimage missing")?
        .clone();
    Ok((selected, active_root))
}

fn require_deleted_postimage(
    before: &RegistryRows,
    after: &RegistryRows,
    deleted_id: [u8; 16],
) -> Result<()> {
    let mut expected = before.clone();
    ensure!(
        expected.remove(&deleted_id).is_some(),
        "selected registry preimage disappeared"
    );
    ensure!(
        &expected == after,
        "extension registry postimage after delete differs from the complete typed plan"
    );
    Ok(())
}

fn pg_param_names_and_jobs(
    reader: &mut PostgresMetadataReader<'_>,
) -> Result<(Vec<String>, Option<Vec<u8>>)> {
    let mut names = Vec::new();
    let mut job_blob = None;
    reader.select(
        "SELECT filename::text, partno, binarydata FROM ONLY public.params WHERE lower(filename::text) LIKE 'dbnames-ext-%' OR filename::text LIKE '%__%' OR lower(filename::text) = 'b5156fba-6391-4a93-8888-7c063a551319'",
        &mut |row| {
            ensure!(row.len() == 3, "invalid PostgreSQL Params preflight row");
            let name = pg_text(&row, 0)?.to_owned();
            let part = pg_number(&row, 1)?;
            if name.eq_ignore_ascii_case(JobLayout::SERVICE_ID) {
                ensure!(part == 0 && job_blob.is_none(), "multipart scheduled-job Params");
                job_blob = Some(crate::module_blob::inflate_raw(&pg_binary(&row, 2)?)?);
            }
            names.push(name);
            Ok(())
        },
    )?;
    Ok((names, job_blob))
}

fn pg_staged_count(reader: &mut PostgresMetadataReader<'_>, prefix: &str) -> Result<usize> {
    let parsed = uuid::Uuid::parse_str(prefix)?;
    ensure!(
        !parsed.is_nil() && parsed.hyphenated().to_string() == prefix,
        "invalid extension namespace prefix"
    );
    let mut total = None;
    let query =
        format!("SELECT count(*) FROM ONLY public.configcassave WHERE filename LIKE '{prefix}__%'");
    reader.select(&query, &mut |row| {
        ensure!(
            total.is_none() && row.len() == 1,
            "invalid PostgreSQL stage count receipt"
        );
        total = Some(usize::try_from(pg_number(&row, 0)?)?);
        Ok(())
    })?;
    total.context("missing PostgreSQL stage count receipt")
}

fn pg_delete(
    writer: &mut PostgresExtensionPropertyWriter<'_>,
    name: &str,
    requested: Option<Version>,
) -> Result<()> {
    let (before, selected, prefix, staged_count) = {
        let mut reader = writer.reader()?;
        postgres_layout(&mut reader)?;
        pg_layout(&mut reader)?;
        pg_settled_for_activation(&mut reader)?;
        let before = pg_rows(&mut reader)?;
        let (selected, active_root) = check_rows(&before, name)?;
        let prefix = extension_namespace_prefix(selected.id);
        let (param_names, job_blob) = pg_param_names_and_jobs(&mut reader)?;
        require_no_owned_storage_params(
            param_names.iter().map(String::as_str),
            &prefix,
            job_blob.as_deref(),
        )?;
        if let Some(root) = active_root {
            verify_archive(&read_archive(root, requested, |hashes| {
                hashes
                    .iter()
                    .map(|&hash| Ok((hash, pg_parts(&mut reader, hash)?)))
                    .collect()
            })?)?;
        }
        let staged_count = pg_staged_count(&mut reader, &prefix)?;
        (before, selected, prefix, staged_count)
    };
    let Epoch::Pg(previous) = selected.epoch else {
        bail!("invalid PostgreSQL registry epoch");
    };
    writer.delete_selected(selected.id, previous, &prefix, staged_count)?;
    let mut reader = writer.reader()?;
    require_deleted_postimage(&before, &pg_rows(&mut reader)?, selected.id)?;
    ensure!(
        pg_staged_count(&mut reader, &prefix)? == 0,
        "deleted extension stage rows remained in PostgreSQL ConfigCASSave"
    );
    pg_settled_for_activation(&mut reader)?;
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn postgres(target: &PgTarget, name: &str, requested: Option<Version>) -> Result<()> {
    mutate_postgres_active_extension(target, |writer| pg_delete(writer, name, requested))
}

fn ms_delete(
    session: &mut dyn SqlSession,
    database: &str,
    name: &str,
    requested: Option<Version>,
) -> Result<()> {
    let counts = protect_mssql_extension_write(session, database)?;
    mssql_layout(session)?;
    mssql_cas_layout(session)?;
    mssql_settled_for_activation(session, &counts)?;
    let before = sql_rows(session)?;
    ensure!(
        u64::try_from(before.len())? == counts["_ExtensionsInfo"],
        "registry differs from locked census"
    );
    let (selected, active_root) = check_rows(&before, name)?;
    let prefix = extension_namespace_prefix(selected.id);

    let mut param_names = Vec::new();
    let mut job_blob = None;
    session.read_rows(
        "SELECT FileName, CONVERT(bigint, PartNo), BinaryData FROM dbo.Params OPTION (EXPAND VIEWS)",
        &[],
        &mut |row| {
            ensure!(row.values.len() == 3, "invalid MSSQL Params preflight row");
            let file_name = row.text(0)?.to_owned();
            let part = row.i64(1)?;
            if file_name.eq_ignore_ascii_case(JobLayout::SERVICE_ID) {
                ensure!(part == 0 && job_blob.is_none(), "multipart scheduled-job Params");
                job_blob = Some(crate::module_blob::inflate_raw(row.binary(2)?)?);
            }
            param_names.push(file_name);
            Ok(())
        },
    )?;
    require_no_owned_storage_params(
        param_names.iter().map(String::as_str),
        &prefix,
        job_blob.as_deref(),
    )?;

    if let Some(root) = active_root {
        verify_archive(&read_archive(root, requested, |hashes| {
            hashes
                .iter()
                .map(|&hash| Ok((hash, mssql_parts(session, hash, counts["ConfigCAS"])?)))
                .collect()
        })?)?;
    }

    let stage_pattern = format!("{prefix}__%");
    let count_rows = session.query_rows(
        "SELECT COUNT_BIG(*) FROM dbo.ConfigCASSave WHERE FileName LIKE @P1 OPTION (EXPAND VIEWS)",
        &[SqlParam::Text(&stage_pattern)],
    )?;
    let staged_count = match count_rows.as_slice() {
        [row] if row.values.len() == 1 => usize::try_from(row.i64(0)?)?,
        _ => bail!("invalid MSSQL stage count receipt"),
    };
    let Epoch::Ms(previous) = selected.epoch else {
        bail!("invalid SQL Server registry epoch");
    };
    crate::cancel::check()?;

    if staged_count > 0 {
        let deleted_stage = session.query_rows(
            "DELETE FROM dbo.ConfigCASSave WHERE FileName LIKE @P1; SELECT CONVERT(bigint, @@ROWCOUNT)",
            &[SqlParam::Text(&stage_pattern)],
        )?;
        let affected = match deleted_stage.as_slice() {
            [row] if row.values.len() == 1 => usize::try_from(row.i64(0)?)?,
            _ => bail!("invalid MSSQL stage delete receipt"),
        };
        ensure!(
            affected == staged_count,
            "SQL Server extension stage delete count differed from verified preimage"
        );
    }

    let deleted_reg = session.query_rows(
        "DELETE FROM dbo._ExtensionsInfo WHERE _IDRRef=@P1 AND _Version=@P2; SELECT CONVERT(bigint, @@ROWCOUNT)",
        &[SqlParam::Binary(&selected.id), SqlParam::Binary(&previous)],
    )?;
    let reg_affected = match deleted_reg.as_slice() {
        [row] if row.values.len() == 1 => row.i64(0)?,
        _ => bail!("invalid SQL Server delete receipt"),
    };
    ensure!(
        reg_affected == 1,
        "SQL Server extension delete did not affect exactly one row"
    );

    require_deleted_postimage(&before, &sql_rows(session)?, selected.id)?;
    let remaining_stage = session.query_rows(
        "SELECT COUNT_BIG(*) FROM dbo.ConfigCASSave WHERE FileName LIKE @P1 OPTION (EXPAND VIEWS)",
        &[SqlParam::Text(&stage_pattern)],
    )?;
    ensure!(
        matches!(remaining_stage.as_slice(), [row] if row.values.len() == 1 && row.i64(0)? == 0),
        "deleted extension stage rows remained in SQL Server ConfigCASSave"
    );
    crate::cancel::check()?;
    Ok(())
}

pub(super) fn mssql(
    sql: &SqlExec,
    database: &str,
    name: &str,
    requested: Option<Version>,
) -> Result<()> {
    let client = sql
        .client()
        .context("extension delete requires own built-in MSSQL client")?;
    let quoted = ibcmd_config_apply::mssql_config_apply::model::quote_ident(database)?;
    let work = format!(
        "USE {quoted}; SET XACT_ABORT ON; SET NOCOUNT ON; SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; SET LOCK_TIMEOUT 0; BEGIN TRANSACTION;"
    );
    client.run_script_with_precommit_guarded(
        &work,
        ScriptVariables::Refuse,
        &mut || crate::cancel::check().map_err(Into::into),
        &mut |session| ms_delete(session, database, name, requested),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u8, name: &str, order: i64) -> RegistryRow {
        RegistryRow {
            id: [id; 16],
            name: name.to_owned(),
            order,
            purpose: 1,
            scope: 1,
            distributed: false,
            blob: vec![1, 2, 3],
            master: L::EMPTY_FILE_MASTER_NODE.to_owned(),
            update_time: "2026-12-11 00:00:00".to_owned(),
            epoch: Epoch::Pg(2),
        }
    }

    #[test]
    fn deleted_postimage_requires_exact_remaining_rows() {
        let a = row(1, "ExtA", 1);
        let b = row(2, "ExtB", 2);
        let before = RegistryRows::from([(a.id, a.clone()), (b.id, b.clone())]);
        let exact_after = RegistryRows::from([(a.id, a.clone())]);
        require_deleted_postimage(&before, &exact_after, b.id).unwrap();

        let mut altered = a.clone();
        altered.order = 99;
        let drifted = RegistryRows::from([(altered.id, altered)]);
        assert!(require_deleted_postimage(&before, &drifted, b.id).is_err());
        assert!(require_deleted_postimage(&before, &before, b.id).is_err());
    }

    #[test]
    fn owned_storage_params_guard_refuses_extension_dbnames_and_scheduled_jobs() {
        let prefix = "c6158be2-cee4-11f1-927d-7af14648ae20";
        require_no_owned_storage_params(["DBNames", "DBNames-Ext-1"], prefix, None).unwrap();
        assert!(
            require_no_owned_storage_params(
                ["DBNames", &format!("DBNames-Ext-{prefix}")],
                prefix,
                None
            )
            .is_err()
        );
        let owned_custom = format!("{prefix}__custom");
        assert!(require_no_owned_storage_params([owned_custom.as_str()], prefix, None).is_err());
        let service = ibcmd_restructure::scheduled_jobs::Service::default()
            .with_group(prefix, vec![])
            .unwrap()
            .to_bytes();
        assert!(require_no_owned_storage_params(["DBNames"], prefix, Some(&service)).is_err());
    }
}
