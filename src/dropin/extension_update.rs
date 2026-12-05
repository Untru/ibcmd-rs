//! Local registry-only extension property mutation. No platform command.
use super::{
    EXIT_FAILED,
    parse::{ExtensionScopeRequest, ExtensionUpdateRequest},
    read_requested_password, sql_server_name,
};
use crate::{
    infobase::{ConnectionRequest, PlatformNeed, resolve_connection},
    sql::{SqlExec, SqlOptions},
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_mssql_extensions::{
    cas::{CasGraphError, CasHash, CasManifest, CasStorageRow, resolve_cas_storage_image},
    registry::{
        NativeRegistryEntry, RegistryPropertyPlan, decode_extension_zipped_info,
        file_registry_update_epoch, plan_registry_property_update,
        validate_native_registry_inventory,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::Path,
};
pub(super) mod sql;

pub(super) fn run(mut request: ExtensionUpdateRequest) -> i32 {
    if request.name.chars().any(char::is_control)
        || request.name.encode_utf16().count()>ibcmd_schema::extension_registry::SqlExtensionStorageLayout::EXTENSION_NAME_UTF16_UNITS
    {
        eprintln!("[ERROR] Недопустимое имя расширения");
        return EXIT_FAILED;
    }
    let ending = if cfg!(windows) { "\r\n" } else { "\n" };
    if let Err(error) = write!(
        std::io::stdout().lock(),
        "[INFO] Установка свойств расширения: '{}'{}",
        request.name,
        ending
    ) {
        eprintln!("[ERROR] {error}");
        return EXIT_FAILED;
    }
    let result = (|| -> Result<()> {
        read_requested_password(&mut request.common).map_err(anyhow::Error::msg)?;
        let common = &request.common;
        let server = common.db_server.as_deref().map(sql_server_name);
        let password_env = common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW");
        let config = resolve_connection(ConnectionRequest {
            settings: common.settings.as_deref(),
            native_config: common.native_config.as_deref(),
            format: None,
            platform: common.platform,
            source_version: common.source_version,
            db_path: common.db_path.as_deref(),
            dbms: common.dbms.as_deref(),
            db_server: server.as_deref(),
            db_name: common.db_name.as_deref(),
            db_user: common.db_user.as_deref(),
            db_pwd: common.db_pwd.as_deref(),
            db_pwd_env: password_env,
            need: PlatformNeed::Given,
        })?;
        if let Some(path) = &config.file_infobase {
            return file(path, &request);
        }
        if let Some(target) = config.postgres()? {
            return sql::postgres(&target, &request);
        }
        crate::infobase::ensure_mssql(&config.dbms)?;
        let sql = SqlExec::from_options(SqlOptions {
            sqlcmd: None,
            bcp: None,
            server: &config.db_server,
            user: config.db_user.as_deref(),
            password: config.db_pwd.as_deref(),
            password_env,
            trust_server_certificate: common.trust_server_certificate,
        })?;
        sql::mssql(&sql, &config.db_name, &request)
    })();
    match result {
        Ok(()) => {
            if let Err(error) = write!(
                std::io::stdout().lock(),
                "[INFO] Установка свойств расширения: '{}' успешно завершено{}",
                request.name,
                ending
            ) {
                eprintln!("[ERROR] Extension update completed, but stdout failed: {error}");
                EXIT_FAILED
            } else {
                0
            }
        }
        Err(error) => {
            eprintln!("[ERROR] {error:#}");
            EXIT_FAILED
        }
    }
}

fn validate_scope(request: &ExtensionUpdateRequest, scope: i64) -> Result<()> {
    ensure!(scope == 1, "unclassified data-separation extension scope");
    ensure!(
        request.scope != Some(ExtensionScopeRequest::DataSeparation),
        "изменение области действия расширения на РазделениеДанных не поддерживается для локального реестра"
    );
    Ok(())
}

fn plan(
    request: &ExtensionUpdateRequest,
    blob: &[u8],
    epoch: [u8; 8],
    distributed: bool,
) -> Result<RegistryPropertyPlan> {
    // An own same-value scope request is a no-op. Still validate the
    // selected envelope and prior generation rather than bypassing admission.
    let properties = if request.properties.is_empty() {
        let current = decode_extension_zipped_info(blob)?;
        ibcmd_mssql_extensions::registry::RegistryPropertyUpdate {
            active: Some(current.active),
            ..Default::default()
        }
    } else {
        request.properties.clone()
    };
    Ok(plan_registry_property_update(
        blob,
        epoch,
        distributed,
        &properties,
    )?)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CasPart {
    pub(super) name: String,
    pub(super) part: u32,
    pub(super) size: u64,
    pub(super) attributes: u32,
    pub(super) bytes: Vec<u8>,
}

fn assemble_cas(hash: CasHash, mut parts: Vec<CasPart>) -> Result<Vec<u8>> {
    parts.sort_by_key(|row| row.part);
    let first = parts
        .first()
        .context("active extension CAS row is missing")?;
    let size = first.size;
    let expected = hash.to_hex();
    let mut packed = Vec::new();
    for (index, row) in parts.into_iter().enumerate() {
        crate::cancel::check()?;
        ensure!(
            row.name == expected
                && row.part == u32::try_from(index)?
                && row.size == size
                && row.attributes == 0,
            "unclassified active extension CAS part framing"
        );
        packed.try_reserve(row.bytes.len())?;
        packed.extend(row.bytes);
    }
    let digest = CasHash::for_packed_bytes_checked(&packed, &mut || {
        crate::cancel::check().map_err(|error| CasGraphError::Interrupted(error.to_string()))
    })?;
    ensure!(
        u64::try_from(packed.len())? == size && digest == hash,
        "active extension CAS preimage length or digest differs"
    );
    Ok(packed)
}

fn verify_cas_graph(blob: &[u8], fetch: impl FnMut(CasHash) -> Result<Vec<CasPart>>) -> Result<()> {
    let decoded = decode_extension_zipped_info(blob)?;
    let root = CasHash::parse_hex(&decoded.active_cas_root)?;
    let (_, rows) = read_active_cas_graph(root, fetch)?;
    // The existing content-addressed graph decoder independently verifies
    // every reachable compressed body. No manifest or content is emitted.
    resolve_cas_storage_image(root, rows)?;
    Ok(())
}

/// Fetch just the selected reachable graph; each physical multipart row is
/// admitted independently before the logical CAS graph decoder consumes it.
pub(super) fn read_active_cas_graph(
    root: CasHash,
    mut fetch: impl FnMut(CasHash) -> Result<Vec<CasPart>>,
) -> Result<(u32, Vec<CasStorageRow>)> {
    ensure!(
        root.as_bytes() != &[0; 20],
        "extension has no active configuration image"
    );
    let root_bytes = assemble_cas(root, fetch(root)?)?;
    let manifest = CasManifest::decode(&root_bytes)?;
    ensure!(
        ibcmd_schema::extension_registry::ExtensionRegistryLayout::supports_property_update_manifest(manifest.identity().storage_format),
        "unclassified active extension creation profile"
    );
    let mut rows = Vec::new();
    rows.try_reserve_exact(
        manifest
            .entries()
            .len()
            .checked_add(1)
            .context("CAS manifest row count overflow")?,
    )?;
    rows.push(CasStorageRow::new(root, root_bytes));
    for hash in manifest.referenced_hashes() {
        crate::cancel::check()?;
        ensure!(
            hash != root,
            "self-referencing active extension CAS manifest"
        );
        rows.push(CasStorageRow::new(hash, assemble_cas(hash, fetch(hash)?)?));
    }
    Ok((manifest.identity().storage_format, rows))
}

fn file(path: &Path, request: &ExtensionUpdateRequest) -> Result<()> {
    use ibcmd_filedb::{Cell, Mutation, WriteSession};
    let mut session = ibcmd_filedb::open_for_write(path)?;
    let source = session.snapshot()?;
    for stage in ["CONFIGSAVE", "CONFIGCASSAVE"] {
        ensure!(
            session.config_headers(stage)?.is_empty(),
            "prepared configuration or extension stage must be resolved first"
        );
    }
    for name in ["_EXTENSIONSRESTRUCT", "_EXTENSIONSRESTRUCTNGS"] {
        ensure!(
            session.rows(name)?.is_empty(),
            "unclassified extension restructuring state"
        );
    }
    fn settled_file(session: &mut WriteSession) -> Result<()> {
        for table in ["CONFIG", "PARAMS"] {
            ensure!(
                !session
                    .config_headers(table)?
                    .iter()
                    .any(|row| row.file_name.eq_ignore_ascii_case("dynamicallyupdated")),
                "unclassified main dynamic generation"
            );
        }
        let table = session
            .table("SCHEMASTORAGE")
            .context("missing File SchemaStorage")?;
        ensure!(
            table.fields.iter().map(|f| f.name.as_str()).eq([
                "SCHEMAID",
                "STATUS",
                "CURRENTSCHEMA",
                "NEWGENCREATED",
                "NEWGENDROPPED"
            ]),
            "unclassified File SchemaStorage layout"
        );
        let rows = session.rows("SCHEMASTORAGE")?;
        let [row] = rows.as_slice() else {
            bail!("unclassified File schema generation count");
        };
        let [
            Cell::Number(id),
            Cell::Number(status),
            Cell::Binary(current),
            Cell::Binary(created),
            Cell::Binary(dropped),
        ] = row.as_slice()
        else {
            bail!("unclassified File schema generation");
        };
        ensure!(
            id == "0"
                && status.parse::<i64>()? == crate::restructure::storage::STATUS_IDLE
                && created == crate::restructure::storage::EMPTY_GENERATION
                && dropped == crate::restructure::storage::EMPTY_GENERATION,
            "unfinished File schema generation"
        );
        let schema = session.rows("DBSCHEMA")?;
        ensure!(
            schema.as_slice() == [vec![Cell::Binary(current.clone())]],
            "File DBSchema differs from main generation"
        );
        crate::restructure::schema::DbSchema::parse(current)
            .context("invalid File schema generation")?;
        Ok(())
    }
    settled_file(&mut session)?;
    let snapshot = session.extension_registry_write_snapshot()?;
    let mut names = BTreeSet::new();
    let entries = snapshot
        .entries
        .iter()
        .map(|row| {
            let e = &row.entry;
            ensure!(
                names.insert(e.name.to_lowercase()),
                "ambiguous extension name"
            );
            ensure!(e.scope == 1, "unclassified data-separation extension scope");
            let epoch = file_registry_update_epoch(row.row_version, snapshot.record_counter)?;
            let decoded = decode_extension_zipped_info(&e.zipped_info)?;
            let identity = ibcmd_mssql_extensions::registry::RegistryPropertyUpdate {
                active: Some(decoded.active),
                ..Default::default()
            };
            plan_registry_property_update(
                &e.zipped_info,
                epoch.prior_stamp,
                e.used_in_distributed_infobase,
                &identity,
            )?;
            Ok(NativeRegistryEntry::from_fields(
                e.physical_id,
                e.name.clone(),
                i64::from(e.order),
                i64::from(e.purpose),
                i64::from(e.scope),
                e.used_in_distributed_infobase,
                &e.zipped_info,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    validate_native_registry_inventory(&entries)?;
    let selected = snapshot
        .entries
        .iter()
        .find(|row| row.entry.name == request.name)
        .context("расширение конфигурации не найдено")?;
    validate_scope(request, i64::from(selected.entry.scope))?;
    let epoch = file_registry_update_epoch(selected.row_version, snapshot.record_counter)?;
    let plan = plan(
        request,
        &selected.entry.zipped_info,
        epoch.prior_stamp,
        selected.entry.used_in_distributed_infobase,
    )?;
    // Read the CAS table under the same File lock. All its bytes stay outside
    // the mutation set; only the selected reachable graph is validated.
    let mut cas = BTreeMap::<String, Vec<CasPart>>::new();
    for row in session.config_rows("CONFIGCAS")? {
        crate::cancel::check()?;
        cas.entry(row.file_name.clone()).or_default().push(CasPart {
            name: row.file_name,
            part: row.part_no,
            size: row.data_size,
            attributes: row.attributes,
            bytes: row.binary,
        });
    }
    verify_cas_graph(&selected.entry.zipped_info, |hash| {
        Ok(cas.remove(&hash.to_hex()).unwrap_or_default())
    })?;
    if !plan.changed {
        ensure!(
            session.snapshot()? == source,
            "File source changed during extension update"
        );
        return Ok(());
    }
    let id = selected.entry.physical_id;
    let rows = snapshot.replace_selected(
        id,
        plan.zipped_info,
        plan.used_in_distributed_infobase,
        epoch.new_row_version,
    )?;
    crate::cancel::check()?;
    session.mutate_at_snapshot_guarded(
        &source,
        &[Mutation::Rows {
            table: "_EXTENSIONSINFO",
            rows: &rows,
        }],
        |_| crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string())),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_cas_requires_exact_complete_parts_and_packed_identity() {
        let bytes = b"packed witness".to_vec();
        let hash = CasHash::for_packed_bytes(&bytes);
        let part = CasPart {
            name: hash.to_hex(),
            part: 0,
            size: bytes.len() as u64,
            attributes: 0,
            bytes: bytes.clone(),
        };
        assert_eq!(assemble_cas(hash, vec![part.clone()]).unwrap(), bytes);
        let mut missing = part.clone();
        missing.size += 1;
        assert!(assemble_cas(hash, vec![missing]).is_err());
        let mut duplicate = part.clone();
        duplicate.size *= 2;
        assert!(assemble_cas(hash, vec![duplicate.clone(), duplicate]).is_err());
        let mut altered = part;
        altered.bytes[0] ^= 1;
        assert!(assemble_cas(hash, vec![altered]).is_err());
    }
}
