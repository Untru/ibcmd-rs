//! Read-only named extension export from one locked file infobase.
mod interrupted;

use crate::{
    dropin::{
        extension_bundle::{ExtensionBundleReport, write_bundle},
        extension_output::{atomic_output_verified, certify_report, verify_tree},
        extension_save::{ActiveArchive, capture_file_bundle, capture_file_export},
    },
    legacy_version::InfobaseConfigSourceVersion,
    mssql_dump::{
        StorageImageSourceExportReport,
        cas::{CasHash, CasManifest, CasStorageRow, resolve_cas_storage_image_with_origin},
        extension::BaseIndexProvider,
    },
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_core::storage::{MAX_STORAGE_ENTRIES, MAX_STORAGE_IMAGE_RETAINED_BYTES};
use ibcmd_filedb::{ConfigRow, FileDb};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::Path,
};

#[derive(Debug)]
pub(crate) struct MissingExtension(pub String);
impl fmt::Display for MissingExtension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Операция невозможна: расширение {} не найдено", self.0)
    }
}
impl std::error::Error for MissingExtension {}

fn read_rows(db: &mut FileDb, table: &str) -> Result<Vec<ConfigRow>> {
    Ok(db.config_rows_bounded(
        table,
        MAX_STORAGE_IMAGE_RETAINED_BYTES as u64,
        MAX_STORAGE_ENTRIES,
    )?)
}
fn validate_part(row: &ConfigRow) -> Result<()> {
    if row.attributes != 0 || row.part_no != 0 || row.data_size != row.binary.len() as u64 {
        bail!(
            "extension row {:?}: unsupported Attributes, multipart or inconsistent DataSize",
            row.file_name
        );
    }
    Ok(())
}

enum Captured {
    Legacy(ibcmd_core::storage::StorageImage, BaseIndexProvider),
    Active(ActiveArchive, BaseIndexProvider),
}

fn open_source(path: &Path) -> Result<FileDb> {
    Ok(FileDb::open_source(path, || {
        crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
    })?)
}

pub(crate) fn export(
    db_path: &Path,
    name: &str,
    output: &Path,
    requested: Option<InfobaseConfigSourceVersion>,
) -> Result<(StorageImageSourceExportReport, InfobaseConfigSourceVersion)> {
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none()
            && std::env::var_os("IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT").is_none(),
        "protected extension export cannot use research row overrides"
    );
    let mut held = None;
    let result = atomic_output_verified(
        output,
        || {
            let mut db = open_source(db_path)?;
            let version = infer_dialect(&mut db, name)?;
            ensure!(
                requested.is_none_or(|requested| requested == version),
                "requested source dialect differs from File extension CAS storage profile"
            );
            let capture = match version {
                InfobaseConfigSourceVersion::V2_20 => {
                    let (image, base) = capture_named_27(&mut db, name, version)?;
                    Captured::Legacy(image, base)
                }
                InfobaseConfigSourceVersion::V2_21 | InfobaseConfigSourceVersion::V2_22 => {
                    let (archive, base) = capture_file_export(&mut db, name, Some(version))?;
                    Captured::Active(archive, base)
                }
            };
            held = Some(db);
            Ok((version, capture))
        },
        |(version, capture), payload| {
            let report = match capture {
                Captured::Legacy(image, base) => {
                    crate::mssql_dump::extension::export_extension_image_to_source(
                        &image,
                        payload,
                        version,
                        Some(base),
                    )?
                }
                Captured::Active(archive, base) => {
                    crate::mssql_dump::extension::export_active_extension_rows_to_source(
                        archive.rows,
                        payload,
                        version,
                        base,
                        "storage:file-configcas",
                    )?
                }
            };
            let witness = certify_report(&report, payload)?;
            Ok((report, version, witness))
        },
        |(report, _, witness)| verify_tree(&report.output_dir, witness, true),
    );
    drop(held);
    let (mut report, version, _) = result?;
    report.output_dir = output.to_owned();
    Ok((report, version))
}

pub(crate) fn export_all(
    db_path: &Path,
    output: &Path,
    requested: Option<InfobaseConfigSourceVersion>,
) -> Result<ExtensionBundleReport> {
    let mut held = None;
    let result = write_bundle(output, |writer| {
        let mut db = open_source(db_path)?;
        capture_file_bundle(&mut db, requested, writer)?;
        held = Some(db);
        Ok(())
    });
    drop(held);
    result
}

/// Read only the selected effective manifest under the descriptor used by
/// the following capture. A legacy prepared image may have no active digest.
fn infer_dialect(db: &mut FileDb, name: &str) -> Result<InfobaseConfigSourceVersion> {
    let registry = db.extension_registry_inventory_source()?;
    let folded = name.trim_end_matches(' ').to_lowercase();
    let mut candidates = registry
        .iter()
        .filter(|row| row.name.trim_end_matches(' ').to_lowercase() == folded);
    let selected = candidates
        .next()
        .ok_or_else(|| MissingExtension(name.into()))?;
    ensure!(
        candidates.next().is_none(),
        "ambiguous extension registry name"
    );
    let prefix = format!(
        "{}__",
        crate::mssql_extension_stage::extension_namespace_prefix(selected.physical_id)
    );
    let staged = db
        .config_headers("CONFIGCASSAVE")?
        .iter()
        .any(|row| row.file_name.starts_with(&prefix));
    let (table, root, digest) = if staged {
        ("CONFIGCASSAVE", format!("{prefix}configinfo"), None)
    } else {
        use crate::mssql_extensions::inventory::{NativeRegistryEntry, named_local_active_digest};
        let entries = registry
            .iter()
            .map(|row| {
                NativeRegistryEntry::from_fields(
                    row.physical_id,
                    row.name.clone(),
                    i64::from(row.order),
                    i64::from(row.purpose),
                    i64::from(row.scope),
                    row.used_in_distributed_infobase,
                    &row.zipped_info,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let bytes = named_local_active_digest(&entries, &selected.name)?
            .context("extension has no active configuration image")?;
        let hex = bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let digest = CasHash::parse_hex(&hex)?;
        ("CONFIGCAS", digest.to_hex(), Some(digest))
    };
    let names = BTreeSet::from([root.clone()]);
    let headers = db.config_headers(table)?;
    let mut expected = BTreeMap::new();
    for row in headers {
        if row.file_name.eq_ignore_ascii_case(&root) {
            ensure!(
                row.file_name == root
                    && expected
                        .insert(row.part_no, (row.data_size, row.attributes))
                        .is_none(),
                "ambiguous selected configinfo part"
            );
        }
    }
    let mut rows = db.config_rows_named(table, &names)?;
    rows.sort_unstable_by_key(|row| row.part_no);
    let total = rows
        .first()
        .context("selected extension has no configinfo")?
        .data_size;
    let mut packed = Vec::new();
    for (part, row) in rows.into_iter().enumerate() {
        crate::cancel::check()?;
        ensure!(
            row.file_name == root
                && row.part_no == u32::try_from(part)?
                && row.data_size == total
                && row.attributes == 0
                && expected.remove(&row.part_no) == Some((row.data_size, row.attributes)),
            "unclassified selected configinfo framing"
        );
        packed.try_reserve(row.binary.len())?;
        packed.extend(row.binary);
    }
    ensure!(
        expected.is_empty() && u64::try_from(packed.len())? == total,
        "incomplete selected configinfo payload"
    );
    if let Some(hash) = digest {
        hash.verify_source_bytes(&packed)?;
    }
    let manifest = CasManifest::decode_source(&packed)?;
    let version = match manifest.identity().storage_format {
        _ if legacy_file_manifest(&manifest)
            && (!staged || manifest.identity().storage_format == 80327) =>
        {
            InfobaseConfigSourceVersion::V2_20
        }
        80501 => InfobaseConfigSourceVersion::V2_21,
        80504 => InfobaseConfigSourceVersion::V2_22,
        _ => bail!("unclassified File extension CAS storage profile"),
    };
    if version == InfobaseConfigSourceVersion::V2_21 && selected.name != name {
        return Err(MissingExtension(name.into()).into());
    }
    Ok(version)
}

fn active_content_key(row: &ConfigRow, markers: &mut BTreeSet<String>) -> Result<Option<CasHash>> {
    validate_part(row)?;
    if row.binary.is_empty() && markers.remove(&row.file_name) {
        return Ok(None);
    }
    Ok(Some(CasHash::parse_hex(&row.file_name)?))
}

fn capture_named_27(
    db: &mut FileDb,
    name: &str,
    version: InfobaseConfigSourceVersion,
) -> Result<(ibcmd_core::storage::StorageImage, BaseIndexProvider)> {
    let registry = db.extension_registry_inventory()?;
    // Native 8.3.27 accepts Cyrillic case changes and trailing ASCII spaces;
    // it does not require the caller to reproduce the stored spelling.
    let requested = name.trim_end_matches(' ').to_lowercase();
    let mut matches = registry
        .iter()
        .filter(|row| row.name.to_lowercase() == requested);
    let selected = matches
        .next()
        .ok_or_else(|| MissingExtension(name.into()))?;
    if matches.next().is_some() {
        bail!("extension name {name:?} is ambiguous");
    }
    let mut ids = BTreeSet::new();
    if registry.iter().any(|row| !ids.insert(row.physical_id)) {
        bail!("duplicate physical extension registry identity");
    }
    let pending = match db.object_pending()? {
        Some((true, _)) => {
            bail!("prepared main configuration is not supported for file extension export")
        }
        Some((false, _)) => None,
        None => {
            let saved = read_rows(db, "CONFIGSAVE")?;
            (!saved.is_empty()).then_some(saved)
        }
    };
    if pending.is_some() {
        ensure!(
            registry.len() == 1 && db.config_headers("CONFIGCASSAVE")?.is_empty(),
            "prepared main configuration with multiple or staged extensions"
        );
    }
    ensure!(
        !selected.used_in_distributed_infobase,
        "distributed file extensions are not supported"
    );
    let info = crate::mssql_extensions::decode_file_extension_zipped_info(&selected.zipped_info)
        .with_context(|| format!("invalid file registry envelope for extension {name:?}"))?;
    let prefix = format!(
        "{}__",
        crate::mssql_extension_stage::extension_namespace_prefix(selected.physical_id)
    );
    // A neighbouring installed extension can have a structural marker in
    // the same table. It is not a content hash. Only consume each exact,
    // registered, empty marker once.
    let mut markers: BTreeSet<_> = ids
        .into_iter()
        .map(|id| {
            format!(
                "dbStruFinal{}",
                crate::mssql_extension_stage::extension_namespace_prefix(id)
            )
        })
        .collect();
    let mut active = BTreeMap::<CasHash, CasStorageRow>::new();
    for row in read_rows(db, "CONFIGCAS")? {
        let Some(hash) = active_content_key(&row, &mut markers)? else {
            continue;
        };
        if active
            .insert(hash, CasStorageRow::new(hash, row.binary))
            .is_some()
        {
            bail!("duplicate active CAS row {hash}");
        }
    }
    let mut staged = Vec::new();
    let mut names = BTreeSet::new();
    for row in read_rows(db, "CONFIGCASSAVE")? {
        let Some(logical) = row.file_name.strip_prefix(&prefix) else {
            continue;
        };
        validate_part(&row)?;
        if !names.insert(logical.to_owned()) {
            bail!("duplicate staged extension row {logical:?}");
        }
        staged.push((logical.to_owned(), i32::try_from(row.part_no)?, row.binary));
    }
    let root = if staged.is_empty() {
        CasHash::parse_hex(&info.active_cas_root)?
    } else {
        let packed_root = staged
            .iter()
            .find(|(name, _, _)| name == "configinfo")
            .context("the staged extension has no configinfo")?;
        let manifest = CasManifest::decode(&packed_root.2)?;
        let expected: BTreeMap<_, _> = manifest
            .entries()
            .iter()
            .map(|entry| (entry.logical_name.as_str(), entry.content_hash))
            .collect();
        for (logical, _, packed) in &staged {
            if logical != "configinfo"
                && expected.get(logical.as_str()) != Some(&CasHash::for_packed_bytes(packed))
            {
                bail!("staged extension row {logical:?} is not classified by configinfo");
            }
        }
        let (root, supplied) = crate::mssql_extension_export::staged_cas_rows(staged)?;
        for row in supplied {
            if let Some(old) = active.get(&row.hash) {
                if old.packed != row.packed {
                    bail!("conflicting active and staged CAS row {}", row.hash);
                }
            } else {
                active.insert(row.hash, row);
            }
        }
        root
    };
    let image = resolve_file_cas_image(root, active.into_values().collect())?;
    let base = match pending {
        Some(saved) => interrupted::base(db, saved, &image)?,
        None => crate::mssql_dump::file_extension_base_provider(db, version)?,
    };
    Ok((image, base))
}

// Native 8.3.27 stores the extension's compatibility mode in configinfo.
// The 8.3.14 variant was measured with a feature-free header (revision 216).
fn legacy_file_manifest(manifest: &CasManifest) -> bool {
    let identity = manifest.identity();
    identity.storage_format == 80327
        || (identity.storage_format == 80314 && identity.features.is_empty())
}

fn resolve_file_cas_image(
    root: CasHash,
    rows: Vec<CasStorageRow>,
) -> Result<ibcmd_core::storage::StorageImage> {
    let root_row = rows
        .iter()
        .find(|row| row.hash == root)
        .context("missing file CAS root")?;
    let manifest = CasManifest::decode(&root_row.packed)?;
    if !legacy_file_manifest(&manifest) {
        bail!(
            "file extension storage format {} is not a measured 8.3.27 file profile",
            manifest.identity().storage_format
        );
    }
    let origin = ibcmd_core::storage::StorageOrigin::new(
        ibcmd_core::artifact::StorageProfileId::parse("storage:file-configcas")?,
        ibcmd_core::storage::StorageProvenance::new(&format!("file:configcas-root:{root}"))?,
    );
    Ok(resolve_cas_storage_image_with_origin(root, rows, origin)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(format: u32) -> Result<ibcmd_core::storage::StorageImage> {
        let content = crate::module_blob::deflate_raw(b"clean-room payload").unwrap();
        let hash = CasHash::for_packed_bytes(&content);
        let id = "00000000-0000-0000-0000-000000000001";
        let text = format!(
            "{{0,{{216,0,{{{format},0}}}}}},\r\n{{2,{id},}},\r\n{{1,\"{id}\",{}}}",
            crate::module_blob::encode_base64(hash.as_bytes())
        );
        let packed = crate::module_blob::deflate_raw(text.as_bytes()).unwrap();
        let root = CasHash::for_packed_bytes(&packed);
        resolve_file_cas_image(
            root,
            vec![
                CasStorageRow::new(root, packed),
                CasStorageRow::new(hash, content),
            ],
        )
    }

    #[test]
    fn only_a_single_empty_registered_structure_marker_is_not_a_hash() {
        let marker = "dbStruFinal00000000-0000-0000-0000-000000000001".to_owned();
        let mut row = ConfigRow {
            file_name: marker.clone(),
            part_no: 0,
            attributes: 0,
            data_size: 0,
            binary: vec![],
            creation: ibcmd_filedb::Timestamp([0; 7]),
            modified: ibcmd_filedb::Timestamp([0; 7]),
        };
        let mut markers = BTreeSet::from([marker]);
        row.part_no = 1;
        assert!(active_content_key(&row, &mut markers).is_err());
        row.part_no = 0;
        row.binary.push(1);
        row.data_size = 1;
        assert!(active_content_key(&row, &mut markers).is_err());
        row.binary.clear();
        row.data_size = 0;
        assert!(active_content_key(&row, &mut markers).unwrap().is_none());
        assert!(active_content_key(&row, &mut markers).is_err());
    }

    #[test]
    fn file_cas_refuses_unmeasured_storage_formats() {
        assert!(image(80327).is_ok());
        assert!(image(80314).is_ok());
        for format in [80324, 80501] {
            assert!(
                image(format).is_err(),
                "unmeasured file storage format {format} was accepted"
            );
        }
    }

    #[test]
    fn file_cas_retains_its_file_origin() {
        let image = image(80327).unwrap();
        assert_eq!(
            image.source_profile().unwrap().as_str(),
            "storage:file-configcas"
        );
        assert!(
            image.entries()[0]
                .origin()
                .provenance()
                .as_str()
                .starts_with("file:configcas-root:")
        );
    }
}
