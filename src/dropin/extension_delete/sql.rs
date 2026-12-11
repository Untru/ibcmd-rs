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
    use crate::sql::{SqlRow, SqlValue};
    use ibcmd_mssql_extensions::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
    };
    use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as S;
    use std::collections::BTreeMap;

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

    fn ms_fixture(profile: u32) -> (RegistryRows, BTreeMap<String, Vec<u8>>) {
        let configuration = uuid::Uuid::from_u128(914);
        let content = crate::module_blob::deflate_raw(b"synthetic shared payload").unwrap();
        let manifest = generate_container_configinfo_manifest(
            &ConfigInfoIdentity {
                storage_format: profile,
                configuration_id: configuration,
                descriptor: b"opaque fixture descriptor".to_vec(),
                features: Vec::new(),
            },
            &[ExtensionStageRow::new(
                configuration.to_string(),
                content.clone(),
            )],
        )
        .unwrap();
        let packed = crate::module_blob::deflate_raw(&manifest).unwrap();
        let root = CasHash::for_packed_bytes(&packed);
        let cas = [packed, content]
            .into_iter()
            .map(|bytes| (CasHash::for_packed_bytes(&bytes).to_hex(), bytes))
            .collect();
        let mut blob = L::MAGIC.to_vec();
        blob.extend(root.as_bytes());
        blob.extend(L::UNSAFE_ENABLED_HEADER);
        blob.extend(1u64.to_be_bytes());
        blob.extend([
            L::BOOL_TRUE,
            L::EMPTY_STRING_MARKER,
            L::UTF8_MARKER,
            1,
            b'x',
            L::EMPTY_STRING_MARKER,
            L::BOOL_TRUE,
            L::BOOL_TRUE,
            0x20,
        ]);
        let rows = [([1u8; 16], "ExtAlpha", 1), ([2u8; 16], "ExtBeta", 2)]
            .into_iter()
            .map(|(id, name, order)| {
                (
                    id,
                    RegistryRow {
                        id,
                        name: name.into(),
                        order,
                        purpose: 0,
                        scope: 1,
                        distributed: false,
                        blob: blob.clone(),
                        master: L::EMPTY_FILE_MASTER_NODE.into(),
                        update_time: "2026-12-11T00:00:00".into(),
                        epoch: Epoch::Ms(2u64.to_be_bytes()),
                    },
                )
            })
            .collect();
        (rows, cas)
    }

    struct MockMsDelete {
        rows: RegistryRows,
        cas: BTreeMap<String, Vec<u8>>,
        cas_save: Vec<String>,
        params: Vec<String>,
    }

    impl SqlSession for MockMsDelete {
        fn read_rows(
            &mut self,
            q: &str,
            params: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            use SqlValue::{Binary as B, Int as I, Text as T};
            let sr = |values: Vec<SqlValue>| SqlRow {
                result_set: 0,
                values,
            };
            if q.starts_with("DECLARE @ibcmd_trancount") {
                each(sr(vec![I(1), I(1)]))?;
            } else if q.starts_with("SELECT CONVERT(bigint,CASE WHEN DB_ID()") {
                let mut row = vec![I(1), I(1)];
                for i in 0..S::MSSQL_PROPERTY_UPDATE_RELATIONS.len() {
                    row.push(I((i + 1) as i64));
                }
                row.extend([I(0), I(0)]);
                each(sr(row))?;
            } else if q.contains(" WITH (TABLOCK") {
                let table = S::MSSQL_PROPERTY_UPDATE_RELATIONS
                    .iter()
                    .find(|name| q.contains(&format!(".dbo.[{name}]")))
                    .unwrap();
                let count = match *table {
                    "_ExtensionsInfo" => self.rows.len() as i64,
                    "ConfigCAS" => self.cas.len() as i64,
                    "ConfigCASSave" => self.cas_save.len() as i64,
                    "Params" => self.params.len() as i64,
                    "DBSchema" | "SchemaStorage" | "_YearOffset" => 1,
                    _ => 0,
                };
                each(sr(vec![I(count)]))?;
            } else if q.starts_with("SELECT COUNT_BIG(*) FROM sys.triggers")
                || q.starts_with("SELECT COUNT_BIG(*) FROM sys.foreign_keys")
                || q.starts_with("SELECT COUNT_BIG(*) FROM sys.sql_expression_dependencies")
            {
                each(sr(vec![I(0)]))?;
            } else if q.starts_with("SELECT OBJECT_NAME(c.object_id)") {
                let (tables, cols): (&[&str], &[(&str, &str, i64, i64, i64)]) =
                    if q.contains("dbo.ConfigCAS") {
                        (
                            &[
                                "Config",
                                "ConfigSave",
                                "ConfigCAS",
                                "ConfigCASSave",
                                "Params",
                            ],
                            S::MSSQL_STORAGE_COLUMNS,
                        )
                    } else {
                        (
                            &["_ExtensionsInfo", "_ExtensionsInfoNGS"],
                            S::MSSQL_REGISTRY_COLUMNS,
                        )
                    };
                for table in tables {
                    for (i, (name, kind, width, precision, scale)) in cols.iter().enumerate() {
                        each(sr(vec![
                            T((*table).into()),
                            I((i + 1) as i64),
                            T((*name).into()),
                            T((*kind).into()),
                            I(*width),
                            I(*precision),
                            I(*scale),
                            I(1),
                        ]))?;
                    }
                }
            } else if q.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.Config ") {
                // empty ordinary main config inventory
            } else if q.starts_with("SELECT CONVERT(nvarchar(max),FileName) FROM dbo.Params ") {
                for name in &self.params {
                    each(sr(vec![T(name.clone())]))?;
                }
            } else if q
                .starts_with("SELECT FileName, CONVERT(bigint, PartNo), BinaryData FROM dbo.Params")
            {
                for name in &self.params {
                    each(sr(vec![T(name.clone()), I(0), B(Vec::new())]))?;
                }
            } else if q.starts_with("SELECT CONVERT(bigint,SchemaID)") {
                let empty = crate::restructure::storage::EMPTY_GENERATION;
                each(sr(vec![
                    I(0),
                    I(crate::restructure::storage::STATUS_IDLE),
                    B(empty.to_vec()),
                    B(empty.to_vec()),
                    B(empty.to_vec()),
                ]))?;
            } else if q.starts_with("SELECT CONVERT(varbinary(max),SerializedData)") {
                each(sr(vec![B(
                    crate::restructure::storage::EMPTY_GENERATION.to_vec()
                )]))?;
            } else if q.starts_with("SELECT CONVERT(bigint,Offset)") {
                each(sr(vec![I(2000)]))?;
            } else if q.starts_with("SELECT COUNT_BIG(*),COALESCE(MAX(DATALENGTH(_ExtName))") {
                each(sr(vec![I(self.rows.len() as i64), I(40), I(200), I(68)]))?;
            } else if q.starts_with("SELECT CONVERT(varbinary(max),_IDRRef)") {
                for row in self.rows.values() {
                    let Epoch::Ms(epoch) = row.epoch else {
                        unreachable!()
                    };
                    each(sr(vec![
                        B(row.id.to_vec()),
                        T(row.name.clone()),
                        I(row.order),
                        I(row.purpose),
                        I(row.scope),
                        B(vec![u8::from(row.distributed)]),
                        B(row.blob.clone()),
                        T(row.master.clone()),
                        T(row.update_time.clone()),
                        B(epoch.to_vec()),
                    ]))?;
                }
            } else if q.starts_with("SELECT COUNT_BIG(*) FROM dbo.ConfigCAS WHERE LOWER(FileName)")
            {
                let [SqlParam::Text(hex)] = params else {
                    unreachable!()
                };
                each(sr(vec![I(i64::from(self.cas.contains_key(*hex)))]))?;
            } else if q.starts_with("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo)")
            {
                let [SqlParam::Text(hex)] = params else {
                    unreachable!()
                };
                if let Some(bytes) = self.cas.get(*hex) {
                    let len = bytes.len() as i64;
                    each(sr(vec![
                        T((*hex).to_owned()),
                        I(0),
                        I(len),
                        I(0),
                        I(len),
                        B(bytes.clone()),
                    ]))?;
                }
            } else if q
                .starts_with("SELECT COUNT_BIG(*) FROM dbo.ConfigCASSave WHERE FileName LIKE @P1")
            {
                let [SqlParam::Text(pattern)] = params else {
                    unreachable!()
                };
                let prefix = pattern.trim_end_matches('%');
                let count = self
                    .cas_save
                    .iter()
                    .filter(|name| name.starts_with(prefix))
                    .count() as i64;
                each(sr(vec![I(count)]))?;
            } else if q.starts_with("DELETE FROM dbo.ConfigCASSave WHERE FileName LIKE @P1") {
                let [SqlParam::Text(pattern)] = params else {
                    unreachable!()
                };
                let prefix = pattern.trim_end_matches('%');
                let before = self.cas_save.len();
                self.cas_save.retain(|name| !name.starts_with(prefix));
                each(sr(vec![I((before - self.cas_save.len()) as i64)]))?;
            } else if q
                .starts_with("DELETE FROM dbo._ExtensionsInfo WHERE _IDRRef=@P1 AND _Version=@P2")
            {
                let [SqlParam::Binary(id), SqlParam::Binary(ver)] = params else {
                    unreachable!()
                };
                let key: [u8; 16] = (*id).try_into().unwrap();
                let removed = match self.rows.get(&key) {
                    Some(row) if matches!(row.epoch, Epoch::Ms(e) if e.as_slice() == *ver) => {
                        self.rows.remove(&key);
                        1
                    }
                    _ => 0,
                };
                each(sr(vec![I(removed)]))?;
            } else {
                bail!("unexpected synthetic MSSQL delete query: {q}");
            }
            Ok(())
        }
    }

    #[test]
    fn mssql_delete_removes_selected_row_and_stage_preserving_peer_and_shared_cas() {
        for (profile, version) in [(80_327, Version::V2_20), (80_501, Version::V2_21)] {
            let (rows, cas) = ms_fixture(profile);
            let alpha_prefix = extension_namespace_prefix([1u8; 16]);
            let beta_prefix = extension_namespace_prefix([2u8; 16]);
            let mut session = MockMsDelete {
                rows: rows.clone(),
                cas: cas.clone(),
                cas_save: vec![
                    format!("{alpha_prefix}__root"),
                    format!("{alpha_prefix}__configinfo"),
                    format!("{beta_prefix}__root"),
                ],
                params: vec!["DBNames".into()],
            };
            ms_delete(&mut session, "ib", "ExtAlpha", Some(version)).unwrap();
            assert_eq!(session.rows.len(), 1);
            assert_eq!(session.rows.get(&[2u8; 16]), rows.get(&[2u8; 16]));
            assert_eq!(session.cas, cas, "shared ConfigCAS rows must stay intact");
            assert_eq!(
                session.cas_save,
                vec![format!("{beta_prefix}__root")],
                "peer stage rows must stay intact"
            );
            // Repeat delete refuses with MissingExtensionDelete.
            let repeat = ms_delete(&mut session, "ib", "ExtAlpha", Some(version)).unwrap_err();
            assert!(
                repeat
                    .downcast_ref::<super::super::MissingExtensionDelete>()
                    .is_some()
            );
        }
    }

    #[test]
    fn mssql_delete_refuses_owned_dbnames_without_mutating_state() {
        let (rows, cas) = ms_fixture(80_501);
        let alpha_prefix = extension_namespace_prefix([1u8; 16]);
        let mut session = MockMsDelete {
            rows: rows.clone(),
            cas: cas.clone(),
            cas_save: vec![format!("{alpha_prefix}__root")],
            params: vec!["DBNames".into(), format!("DBNames-Ext-{alpha_prefix}")],
        };
        let err = ms_delete(&mut session, "ib", "ExtAlpha", Some(Version::V2_21)).unwrap_err();
        assert!(format!("{err:#}").contains("собственным пространством таблиц"));
        assert_eq!(session.rows, rows);
        assert_eq!(session.cas_save.len(), 1);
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
