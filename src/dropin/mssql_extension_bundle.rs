//! Settled local extension bundle from one protected SQL Server session.
use super::{
    extension_bundle::{ExtensionBundleReport, write_bundle},
    extension_query::mssql_inventory,
    extension_update::{
        read_active_cas_graph,
        sql::{ms_cas, ms_settled, mssql_work},
    },
};
use crate::{
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::extension::{BaseIndexProvider, mssql_extension_base_provider},
    sql::{ScriptVariables, SqlExec, SqlSession},
};
use anyhow::{Context, Result, ensure};
use ibcmd_core::storage::StorageImage;
use ibcmd_mssql_extensions::{
    cas::{CasHash, resolve_cas_storage_image},
    registry::all_local_active_roots,
};
use ibcmd_schema::extension_registry::{
    ExtensionCreationProfile as Profile, SqlExtensionStorageLayout as S,
};
use std::{collections::BTreeSet, path::Path};

pub(super) fn storage_layout(session: &mut dyn SqlSession) -> Result<()> {
    let mut seen = BTreeSet::new();
    session.read_rows("SELECT OBJECT_NAME(c.object_id),CONVERT(bigint,c.column_id),c.name,t.name,CONVERT(bigint,c.max_length),CONVERT(bigint,c.precision),CONVERT(bigint,c.scale),CONVERT(bigint,CASE WHEN c.is_nullable=0 AND c.is_computed=0 AND c.is_identity=0 AND c.is_sparse=0 AND c.is_column_set=0 AND c.is_rowguidcol=0 AND c.is_hidden=0 AND c.is_filestream=0 AND c.generated_always_type=0 AND c.user_type_id=c.system_type_id AND t.is_user_defined=0 THEN 1 ELSE 0 END) FROM sys.columns c JOIN sys.types t ON t.user_type_id=c.user_type_id WHERE c.object_id IN (OBJECT_ID(N'dbo.Config',N'U'),OBJECT_ID(N'dbo.ConfigSave',N'U'),OBJECT_ID(N'dbo.ConfigCAS',N'U'),OBJECT_ID(N'dbo.ConfigCASSave',N'U'),OBJECT_ID(N'dbo.Params',N'U'))", &[], &mut |row| {
        ensure!(row.values.len()==8,"invalid SQL Server extension multipart catalog");
        let table=row.text(0)?;
        let ordinal=usize::try_from(row.i64(1)?)?;
        ensure!(matches!(table,"Config"|"ConfigSave"|"ConfigCAS"|"ConfigCASSave"|"Params") && seen.insert((table.to_owned(),ordinal)),"unclassified SQL Server extension multipart catalog");
        let expected=ordinal.checked_sub(1).and_then(|index|S::MSSQL_STORAGE_COLUMNS.get(index));
        ensure!(expected==Some(&(row.text(2)?,row.text(3)?,row.i64(4)?,row.i64(5)?,row.i64(6)?)) && row.i64(7)?==1,"unclassified SQL Server extension multipart column {table}/{ordinal}");
        Ok(())
    })?;
    ensure!(
        seen.len() == 5 * S::MSSQL_STORAGE_COLUMNS.len(),
        "incomplete SQL Server extension multipart catalog"
    );
    Ok(())
}

fn dialect(format: u32, requested: Option<Version>) -> Result<Version> {
    let observed = match Profile::from_storage_format(format)
        .context("unclassified SQL Server extension CAS storage profile")?
    {
        Profile::V8327 => Version::V2_20,
        Profile::V851529 => Version::V2_21,
    };
    ensure!(
        requested.is_none_or(|version| version == observed),
        "requested source dialect does not match the admitted extension CAS storage profile"
    );
    Ok(observed)
}

/// The transaction owner has locked every fixed relation and admitted full
/// metadata visibility. Register every name before staging the first image;
/// an error at any child returns to the transaction owner without publication.
fn read_all<Sink>(
    session: &mut dyn SqlSession,
    requested: Option<Version>,
    sink: &mut Sink,
    register: impl FnOnce(&mut Sink, &[(String, CasHash)]) -> Result<()>,
    mut write: impl FnMut(&mut Sink, &str, &StorageImage, Version, BaseIndexProvider) -> Result<()>,
) -> Result<()> {
    storage_layout(session)?;
    ms_settled(session)?;
    let inventory = mssql_inventory(session)?;
    let roots = all_local_active_roots(&inventory)?;
    register(sink, &roots)?;
    if roots.is_empty() {
        return Ok(());
    }
    // Base descriptors and their dialect are derived now, once, on this very
    // session. The immutable provider used by each writer cannot resume SQL.
    let base = mssql_extension_base_provider(session)?;
    for (name, root) in roots {
        crate::cancel::check()?;
        let (format, rows) = read_active_cas_graph(root, |hash| ms_cas(session, hash))
            .with_context(|| format!("failed to read extension {name:?}"))?;
        let version = dialect(format, requested)?;
        let image = resolve_cas_storage_image(root, rows)?;
        write(sink, &name, &image, version, base.clone())
            .with_context(|| format!("failed to write extension {name:?}"))?;
    }
    crate::cancel::check()?;
    Ok(())
}

pub(crate) fn export_all(
    sql: &SqlExec,
    database: &str,
    output: &Path,
    requested: Option<Version>,
) -> Result<ExtensionBundleReport> {
    write_bundle(output, |writer| {
        let client = sql
            .client()
            .context("extension bundle requires the built-in SQL Server client")?;
        // The TDS transaction owner verifies the transaction/session/database
        // before and after the callback, then confirms COMMIT. Only after
        // this result succeeds may the outer bundle writer publish its tree.
        client.run_script_with_precommit(
            &mssql_work(database, false)?,
            ScriptVariables::Refuse,
            &mut |session| {
                read_all(
                    session,
                    requested,
                    writer,
                    |writer, roots| {
                        writer.register_names(roots.iter().map(|(name, _)| name.as_str()))
                    },
                    |writer, name, image, version, base| {
                        writer.write_image(name, image, version, base)
                    },
                )
            },
        )?;
        Ok(())
    })
}

pub(super) fn capture_active_archive(
    sql: &SqlExec,
    database: &str,
    name: &str,
    requested: Option<Version>,
) -> Result<super::extension_save::ActiveArchive> {
    let client = sql
        .client()
        .context("extension save requires the built-in SQL Server client")?;
    let mut archive = None;
    client.run_script_with_precommit(
        &mssql_work(database, false)?,
        ScriptVariables::Refuse,
        &mut |session| {
            storage_layout(session)?;
            ms_settled(session)?;
            let inventory = mssql_inventory(session)?;
            let root = ibcmd_mssql_extensions::registry::named_local_active_root(&inventory, name)?
                .ok_or_else(|| crate::file_extension_export::MissingExtension(name.into()))?;
            let (_, rows) = read_active_cas_graph(root, |hash| ms_cas(session, hash))?;
            archive = Some(super::extension_save::archive_rows(root, rows, requested)?);
            Ok(())
        },
    )?;
    archive.context("extension save did not capture a protected SQL generation")
}

#[cfg(test)]
pub(super) fn read_bundle_for_test(
    session: &mut dyn SqlSession,
    requested: Option<Version>,
    registered: &mut Vec<String>,
    images: &mut Vec<(String, Version, usize)>,
) -> Result<()> {
    read_all(
        session,
        requested,
        &mut (registered, images),
        |sink, roots| {
            sink.0.extend(roots.iter().map(|(name, _)| name.clone()));
            Ok(())
        },
        |sink, name, image, version, _| {
            sink.1
                .push((name.to_owned(), version, image.entries().len()));
            Ok(())
        },
    )
}
