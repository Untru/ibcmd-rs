//! Own settled local extension property mutation, on the same protected CAS
//! graph and physical registry preimage as the active source readers.
pub(super) mod sql;

use super::{
    EXIT_FAILED,
    extension_save::{self, ActiveArchive},
    parse::{ExtensionScopeRequest, ExtensionUpdateRequest},
    postgres_apply, read_requested_password, sql_server_name,
};
use crate::{
    legacy_version::InfobaseConfigSourceVersion as Version,
    mssql_dump::cas::CasHash,
    mssql_extensions::{
        inventory::{NativeRegistryEntry, named_local_active_digest_for_update},
        update::{
            RegistryPropertyPlan, file_registry_update_epoch, plan_registry_property_update,
            require_registry_epoch,
        },
    },
    sql::{SqlExec, SqlOptions},
};
use anyhow::{Context, Result, ensure};
use ibcmd_schema::extension_registry::SqlExtensionStorageLayout as L;
use std::{io::Write, path::Path};

pub(super) fn run(mut request: ExtensionUpdateRequest) -> i32 {
    let result = (|| -> Result<()> {
        let _engine = ibcmd_cancel::engine();
        ensure!(
            !request.name.is_empty()
                && !request.name.chars().any(char::is_control)
                && request.name.encode_utf16().count() <= L::EXTENSION_NAME_UTF16_UNITS,
            "invalid extension name"
        );
        ensure!(
            request.scope != Some(ExtensionScopeRequest::DataSeparation),
            "изменение области действия расширения на РазделениеДанных не поддерживается"
        );
        ensure!(
            std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
            "extension update cannot use a research row override"
        );
        read_requested_password(&mut request.common).map_err(anyhow::Error::msg)?;
        let common = &request.common;
        let config = postgres_apply::resolve(common)?;
        let requested = config
            .xml_version_given
            .then(|| config.legacy_source_version())
            .transpose()?;
        let ending = if cfg!(windows) { "\r\n" } else { "\n" };
        write!(
            std::io::stdout().lock(),
            "[INFO] Установка свойств расширения: '{}'{}",
            request.name,
            ending
        )?;
        if let Some(path) = &config.file_infobase {
            file(path, &request, requested)?;
        } else if let Some(target) = config.postgres()? {
            sql::postgres(&target, &request, requested)?;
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
            sql::mssql(&sql, &config.db_name, &request, requested)?;
        }
        write!(
            std::io::stdout().lock(),
            "[INFO] Установка свойств расширения: '{}' успешно завершено{}",
            request.name,
            ending
        )
        .context("extension update completed, but stdout failed")?;
        Ok(())
    })();
    match result {
        Ok(()) => 0,
        Err(error) => {
            let message = format!("{error:#}");
            eprintln!("[ERROR] {message}");
            crate::error_report::record_error(Some("infobase config extension update"), &message);
            EXIT_FAILED
        }
    }
}

fn plan(
    request: &ExtensionUpdateRequest,
    blob: &[u8],
    epoch: [u8; 8],
    distributed: bool,
) -> Result<RegistryPropertyPlan> {
    ensure!(
        request.scope != Some(ExtensionScopeRequest::DataSeparation),
        "unclassified data-separation extension scope"
    );
    if request.properties.is_empty() {
        ensure!(
            request.scope == Some(ExtensionScopeRequest::Infobase),
            "extension update has no properties"
        );
        require_registry_epoch(blob, epoch)?;
        return Ok(RegistryPropertyPlan {
            zipped_info: blob.to_vec(),
            used_in_distributed_infobase: distributed,
            changed: false,
        });
    }
    Ok(plan_registry_property_update(
        blob,
        epoch,
        distributed,
        &request.properties,
    )?)
}

fn select(entries: &[NativeRegistryEntry], name: &str) -> Result<CasHash> {
    let digest = named_local_active_digest_for_update(entries, name)?
        .context("расширение конфигурации не найдено")?;
    let hex = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok(CasHash::parse_hex(&hex)?)
}

/// All selected packed parts have already passed complete census, hash and
/// manifest validation. Check full raw-DEFLATE framing of each reachable
/// body too, without materializing its uncompressed content.
pub(in crate::dropin) fn verify_archive(archive: &ActiveArchive) -> Result<()> {
    use flate2::{Decompress, FlushDecompress, Status};
    for bytes in archive.rows.values() {
        let mut decoder = Decompress::new(false);
        let mut buffer = [0; 8192];
        loop {
            crate::cancel::check()?;
            let before_in = decoder.total_in();
            let before_out = decoder.total_out();
            let offset = usize::try_from(before_in)?;
            let status =
                decoder.decompress(&bytes[offset..], &mut buffer, FlushDecompress::None)?;
            if status == Status::StreamEnd {
                ensure!(
                    decoder.total_in() == u64::try_from(bytes.len())?,
                    "active CAS body has trailing compressed bytes"
                );
                break;
            }
            ensure!(
                decoder.total_in() > before_in || decoder.total_out() > before_out,
                "active CAS body is truncated"
            );
        }
    }
    Ok(())
}

fn file(path: &Path, request: &ExtensionUpdateRequest, requested: Option<Version>) -> Result<()> {
    let mut session = ibcmd_filedb::open_for_write_source(path, || {
        crate::cancel::check().map_err(|e| ibcmd_filedb::Error::Refused(e.to_string()))
    })?;
    let source = session.snapshot()?;
    session.validate_table_layouts(&[
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
        "SCHEMASTORAGE",
        "DBSCHEMA",
    ])?;
    extension_save::file::require_settled(&mut session)?;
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
    let root = select(&entries, &request.name)?;
    let selected = snapshot
        .entries
        .iter()
        .find(|r| r.entry.name == request.name)
        .context("missing selected registry preimage")?;
    let epoch = file_registry_update_epoch(selected.row_version, snapshot.record_counter)?;
    let outcome = plan(
        request,
        &selected.entry.zipped_info,
        epoch.prior_stamp,
        selected.entry.used_in_distributed_infobase,
    )?;
    verify_archive(&extension_save::file::capture_graph(
        &mut session,
        root,
        requested,
    )?)?;
    if !outcome.changed {
        ensure!(
            session.snapshot()? == source,
            "File source changed during extension update"
        );
        return Ok(());
    }
    let selected_id = selected.entry.physical_id;
    let expected_counter = snapshot
        .record_counter
        .checked_add(1)
        .context("File registry epoch exhausted")?;
    let rows = snapshot.replace_selected(
        selected_id,
        outcome.zipped_info,
        outcome.used_in_distributed_infobase,
        epoch.new_row_version,
    )?;
    crate::cancel::check()?;
    session.mutate_registry_at_snapshot_guarded(&source, &rows, expected_counter, |_| {
        crate::cancel::check().map_err(|e| ibcmd_filedb::Error::Refused(e.to_string()))
    })?;
    Ok(())
}
