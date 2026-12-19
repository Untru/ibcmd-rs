//! Own verified deletion of an existing ordinary local configuration extension
//! across File, PostgreSQL, and SQL Server without invoking native platform tools.
//!
//! Measured against native 8.3.27.2214 and 8.5.1.1529: deleting an ordinary
//! unadopted-storage extension removes only the selected `_ExtensionsInfo`
//! registry row and any `<prefix>__*` rows owned by that extension in
//! `ConfigCASSave`. Active `ConfigCAS` entries and every remaining extension's
//! registry row (including `_ExtOrder` and `_Version`) remain byte-identical.
pub(super) mod sql;

use super::{
    EXIT_FAILED, EXIT_UNSUPPORTED,
    extension_save::{self, cas_digest},
    extension_update::verify_archive,
    parse::Common,
    postgres_apply, read_requested_password, sql_server_name,
};
use crate::{
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::cas::CasHash,
    mssql_extension_stage::extension_namespace_prefix,
    mssql_extensions::{
        inventory::{NativeRegistryEntry, named_local_active_digest_for_update},
        update::{file_registry_update_epoch, require_registry_epoch},
    },
    sql::{SqlExec, SqlOptions},
};
use anyhow::{Context, Result, ensure};
use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as L;
use ibcmd_schema::extension_schema::ExtensionScheduledJobsLayout as JobLayout;
use std::{fmt, io::Write, path::Path};

#[derive(Debug)]
pub(super) struct MissingExtensionDelete(pub String);

impl fmt::Display for MissingExtensionDelete {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Операция не может быть выполнена, так как расширение конфигурации '{}' не найдено.",
            self.0
        )
    }
}

impl std::error::Error for MissingExtensionDelete {}

pub(super) fn run(mut common: Common, name: String) -> i32 {
    let ending = if cfg!(windows) { "\r\n" } else { "\n" };
    let result = (|| -> Result<()> {
        let _engine = ibcmd_cancel::engine();
        ensure!(
            !name.is_empty()
                && !name.chars().any(char::is_control)
                && name.encode_utf16().count() <= L::EXTENSION_NAME_UTF16_UNITS,
            "invalid extension name"
        );
        ensure!(
            std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
            "extension delete cannot use a research row override"
        );
        read_requested_password(&mut common).map_err(anyhow::Error::msg)?;
        let config = postgres_apply::resolve(&common)?;
        let requested = config
            .xml_version_given
            .then(|| config.legacy_source_version())
            .transpose()?;
        write!(
            std::io::stdout().lock(),
            "[INFO] Удаление расширения: '{}'{ending}",
            name
        )?;
        if let Some(path) = &config.file_infobase {
            file(path, &name, requested)?;
        } else if let Some(target) = config.postgres()? {
            sql::postgres(&target, &name, requested)?;
        } else {
            crate::infobase::ensure_mssql(&config.dbms)?;
            let sql = SqlExec::from_options(SqlOptions {
                sqlcmd: None,
                bcp: None,
                server: &sql_server_name(&config.db_server),
                user: config.db_user.as_deref(),
                password: config.db_pwd.as_deref(),
                password_env: common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
                trust_server_certificate: common.trust_server_certificate
                    || config.trust_server_certificate,
            })?;
            sql::mssql(&sql, &config.db_name, &name, requested)?;
        }
        write!(
            std::io::stdout().lock(),
            "[INFO] Удаление расширения: '{}' успешно завершено{ending}",
            name
        )
        .context("extension delete completed, but stdout failed")?;
        Ok(())
    })();
    const COMMAND: &str = "infobase config extension delete";
    match result {
        Ok(()) => 0,
        Err(error) if error.downcast_ref::<MissingExtensionDelete>().is_some() => {
            let message = error.to_string();
            let _ = write!(std::io::stderr().lock(), "[ERROR] {message}{ending}");
            crate::error_report::record_error(Some(COMMAND), &message);
            EXIT_UNSUPPORTED
        }
        Err(error) => {
            let message = format!("{error:#}");
            let _ = write!(std::io::stderr().lock(), "[ERROR] {message}{ending}");
            crate::error_report::record_error(Some(COMMAND), &message);
            EXIT_FAILED
        }
    }
}

/// Fail closed if `Params` carries any extension-owned DBNames namespace or
/// scheduled-job service record referencing the selected extension.
pub(super) fn require_no_owned_storage_params<'a>(
    param_names: impl IntoIterator<Item = &'a str>,
    prefix: &str,
    scheduled_jobs_payload: Option<&[u8]>,
) -> Result<()> {
    let dbnames_name = format!("dbnames-ext-{prefix}");
    let prefix_lower = prefix.to_ascii_lowercase();
    for raw in param_names {
        let lower = raw.to_ascii_lowercase();
        ensure!(
            lower != dbnames_name && !lower.starts_with(&format!("{prefix_lower}__")),
            "удаление расширения с собственным пространством таблиц ({raw}) не поддерживается"
        );
    }
    if let Some(payload) = scheduled_jobs_payload {
        let service = ibcmd_restructure::scheduled_jobs::Service::parse(payload)?;
        ensure!(
            !service
                .groups
                .iter()
                .any(|group| group.extension.eq_ignore_ascii_case(prefix)),
            "удаление расширения с собственными регламентными заданиями не поддерживается"
        );
    }
    Ok(())
}

/// Select the target extension by exact name, returning `MissingExtensionDelete`
/// when absent. Returns its active CAS root if the extension has an active image.
pub(super) fn select_for_delete(
    entries: &[NativeRegistryEntry],
    name: &str,
) -> Result<Option<CasHash>> {
    let exists = entries.iter().any(|entry| entry.name() == name);
    if !exists {
        return Err(MissingExtensionDelete(name.to_owned()).into());
    }
    if let Some(digest) = named_local_active_digest_for_update(entries, name)? {
        return Ok(Some(cas_digest(digest)?));
    }
    Ok(None)
}

fn file(path: &Path, name: &str, requested: Option<Version>) -> Result<()> {
    let mut session = ibcmd_filedb::open_for_write_source(path, || {
        crate::cancel::check().map_err(|e| ibcmd_filedb::Error::Refused(e.to_string()))
    })?;
    let source = session.snapshot()?;
    session.validate_table_layouts(&[
        "CONFIG",
        "CONFIGSAVE",
        "CONFIGCAS",
        "CONFIGCASSAVE",
        "PARAMS",
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
        "SCHEMASTORAGE",
        "DBSCHEMA",
    ])?;
    extension_save::file::require_settled_for_extension_delete(&mut session)?;
    let snapshot = session.extension_registry_write_snapshot()?;
    let entries = snapshot
        .entries
        .iter()
        .map(|row| {
            crate::cancel::check()?;
            let r = &row.entry;
            let epoch = file_registry_update_epoch(row.row_version, snapshot.record_counter)?;
            require_registry_epoch(&r.zipped_info, epoch.prior_stamp)?;
            Ok(NativeRegistryEntry::from_fields(
                r.physical_id,
                r.name.clone(),
                i64::from(r.order),
                i64::from(r.purpose),
                i64::from(r.scope),
                r.used_in_distributed_infobase,
                &r.zipped_info,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    let active_root = select_for_delete(&entries, name)?;
    let selected = snapshot
        .entries
        .iter()
        .find(|r| r.entry.name == name)
        .context("missing selected registry preimage")?;
    let selected_id = selected.entry.physical_id;
    let prefix = extension_namespace_prefix(selected_id);

    let param_headers = session.config_headers("PARAMS")?;
    let has_job_service = param_headers
        .iter()
        .any(|header| header.file_name.eq_ignore_ascii_case(JobLayout::SERVICE_ID));
    let job_payload = if has_job_service {
        let rows = session.config_rows("PARAMS")?;
        let row = rows
            .into_iter()
            .find(|r| r.file_name.eq_ignore_ascii_case(JobLayout::SERVICE_ID))
            .context("scheduled-job service row disappeared")?;
        Some(crate::module_blob::inflate_raw(&row.binary)?)
    } else {
        None
    };
    require_no_owned_storage_params(
        param_headers.iter().map(|h| h.file_name.as_str()),
        &prefix,
        job_payload.as_deref(),
    )?;

    if let Some(root) = active_root {
        verify_archive(&extension_save::file::capture_graph(
            &mut session,
            root,
            requested,
        )?)?;
    }

    let stage_prefix = format!("{prefix}__");
    let staged_rows = session.config_rows("CONFIGCASSAVE")?;
    let remaining_staged: Vec<_> = staged_rows
        .iter()
        .filter(|row| !row.file_name.starts_with(&stage_prefix))
        .cloned()
        .collect();
    let expected_counter = snapshot
        .record_counter
        .checked_add(1)
        .context("File registry epoch exhausted")?;
    let remaining_registry = snapshot.remove_selected(selected_id)?;

    ensure!(
        session.snapshot()? == source,
        "File source changed during extension delete"
    );
    crate::cancel::check()?;
    if remaining_staged.len() != staged_rows.len() {
        session.mutate_existing_extension_at_snapshot_guarded(
            &source,
            None,
            &remaining_staged,
            &remaining_registry,
            expected_counter,
            |_| crate::cancel::check().map_err(|e| ibcmd_filedb::Error::Refused(e.to_string())),
        )?;
    } else {
        session.mutate_registry_at_snapshot_guarded(
            &source,
            &remaining_registry,
            expected_counter,
            |_| crate::cancel::check().map_err(|e| ibcmd_filedb::Error::Refused(e.to_string())),
        )?;
    }
    Ok(())
}
