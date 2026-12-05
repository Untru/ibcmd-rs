//! Read-only named and complete active extension export from one locked file infobase.
use crate::{
    dropin::{
        extension_bundle::{ExtensionBundleReport, render_image, write_bundle},
        extension_output::atomic_output,
    },
    legacy_version::InfobaseConfigSourceVersion,
    mssql_dump::{
        StorageImageSourceExportReport,
        cas::{CasHash, CasManifest, CasStorageRow},
        extension::BaseIndexProvider,
    },
};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_core::{
    artifact::StorageProfileId,
    storage::{StorageImage, StorageOrigin, StorageProvenance},
};
use ibcmd_filedb::{ConfigRow, FileDb};
use ibcmd_mssql_extensions::registry::{NativeRegistryEntry, all_local_active_roots};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(crate) struct MissingExtension(pub String);
impl fmt::Display for MissingExtension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Операция невозможна: расширение {} не найдено", self.0)
    }
}
impl std::error::Error for MissingExtension {}

struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn read_rows(db: &mut FileDb, table: &str) -> Result<Vec<ConfigRow>> {
    Ok(db.config_rows(table)?)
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

pub(crate) fn export(
    db_path: &Path,
    name: &str,
    output: &Path,
    version: InfobaseConfigSourceVersion,
) -> Result<StorageImageSourceExportReport> {
    if version == InfobaseConfigSourceVersion::V2_21 {
        return export_named_active(db_path, name, output, version);
    }
    ensure!(
        version == InfobaseConfigSourceVersion::V2_20,
        "unclassified File source dialect"
    );
    let mut db = FileDb::open(db_path)?;
    let registry = db.extension_registry()?;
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
    // A pending main configuration can change the base-reference indexes.
    // Its interaction with extension preparation has not been measured.
    if !read_rows(&mut db, "CONFIGSAVE")?.is_empty() {
        bail!("prepared main configuration is not supported for file extension export");
    }
    let info = crate::mssql_extensions::decode_file_extension_zipped_info(&selected.zipped_info)
        .with_context(|| format!("invalid file registry envelope for extension {name:?}"))?;
    let prefix = format!(
        "{}__",
        crate::mssql_extension_stage::extension_namespace_prefix(selected.physical_id)
    );
    let mut active = BTreeMap::<CasHash, CasStorageRow>::new();
    for row in read_rows(&mut db, "CONFIGCAS")? {
        validate_part(&row)?;
        let hash = CasHash::parse_hex(&row.file_name)?;
        if active
            .insert(hash, CasStorageRow::new(hash, row.binary))
            .is_some()
        {
            bail!("duplicate active CAS row {hash}");
        }
    }
    let mut staged = Vec::new();
    let mut names = BTreeSet::new();
    for row in read_rows(&mut db, "CONFIGCASSAVE")? {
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
                && expected.get(logical.as_str())
                    != Some(&CasHash::for_packed_bytes_checked(packed, &mut || {
                        crate::cancel::check().map_err(|error| {
                            crate::mssql_dump::cas::CasGraphError::Interrupted(error.to_string())
                        })
                    })?)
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
    let base = crate::mssql_dump::file_extension_base_provider(&mut db, version)?;
    let result = publish_named_image(&image, output, version, base);
    // Keep db (and its read lock) alive through the named publication.
    drop(db);
    result
}

fn publish_named_image(
    image: &StorageImage,
    output: &Path,
    version: InfobaseConfigSourceVersion,
    base: BaseIndexProvider,
) -> Result<StorageImageSourceExportReport> {
    let stage = Stage(crate::mssql_extension_export::prepare_atomic_staging_root(
        output,
    )?);
    let payload = stage.0.join("payload");
    let mut report = crate::mssql_dump::extension::export_extension_image_to_source(
        image,
        &payload,
        version,
        Some(base),
    )?;
    if report.storage.failed != 0 || report.storage.opaque != 0 {
        bail!(
            "extension writer is incomplete: {} failed and {} opaque storage rows",
            report.storage.failed,
            report.storage.opaque
        );
    }
    // Removing an existing empty directory is atomic with respect to its
    // contents: a concurrent new file makes remove_dir fail, never gets deleted.
    match fs::symlink_metadata(output) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => fs::remove_dir(output)?,
        Ok(_) => bail!(
            "refusing to replace non-directory or link {}",
            output.display()
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::rename(&payload, output)?;
    report.output_dir = output.to_owned();
    Ok(report)
}

fn open_active_source(db_path: &Path) -> Result<FileDb> {
    Ok(FileDb::open_source(db_path, || {
        crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
    })?)
}

fn settled(db: &mut FileDb) -> Result<()> {
    use ibcmd_filedb::Cell;
    for stage in ["CONFIGSAVE", "CONFIGCASSAVE"] {
        ensure!(
            db.config_headers(stage)?.is_empty(),
            "prepared configuration or extension stage must be resolved first"
        );
    }
    for name in ["_EXTENSIONSRESTRUCT", "_EXTENSIONSRESTRUCTNGS"] {
        ensure!(
            db.rows(name)?.is_empty(),
            "unclassified extension restructuring state"
        );
    }
    let config = db
        .config_headers("CONFIG")?
        .into_iter()
        .map(|row| row.file_name.to_ascii_lowercase())
        .collect();
    crate::mssql_dump::config_save::validate_reset_inventory(&config, &BTreeSet::new(), None)?;
    ensure!(
        !db.config_headers("PARAMS")?
            .iter()
            .any(|row| row.file_name.eq_ignore_ascii_case("dynamicallyupdated")),
        "unclassified main dynamic generation"
    );
    let table = db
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
    let rows = db.rows("SCHEMASTORAGE")?;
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
    ensure!(
        db.rows("DBSCHEMA")?.as_slice() == [vec![Cell::Binary(current.clone())]],
        "File DBSchema differs from main generation"
    );
    crate::restructure::schema::DbSchema::parse(current)
        .context("invalid File schema generation")?;
    Ok(())
}

fn file_inventory(db: &mut FileDb) -> Result<Vec<NativeRegistryEntry>> {
    let rows = db.extension_registry_inventory_source()?;
    let mut entries = Vec::new();
    entries.try_reserve_exact(rows.len())?;
    for row in rows {
        crate::cancel::check()?;
        entries.push(NativeRegistryEntry::from_fields(
            row.physical_id,
            row.name,
            i64::from(row.order),
            i64::from(row.purpose),
            i64::from(row.scope),
            row.used_in_distributed_infobase,
            &row.zipped_info,
        )?);
    }
    Ok(entries)
}

fn cas_check() -> std::result::Result<(), crate::mssql_dump::cas::CasGraphError> {
    crate::cancel::check()
        .map_err(|error| crate::mssql_dump::cas::CasGraphError::Interrupted(error.to_string()))
}

fn active_cas_rows(db: &mut FileDb) -> Result<BTreeMap<CasHash, Vec<u8>>> {
    let mut parts = BTreeMap::<CasHash, BTreeMap<u32, ConfigRow>>::new();
    for row in read_rows(db, "CONFIGCAS")? {
        crate::cancel::check()?;
        let hash = CasHash::parse_hex(&row.file_name)?;
        ensure!(
            row.file_name == hash.to_hex() && row.attributes == 0,
            "unclassified File active CAS part"
        );
        ensure!(
            parts
                .entry(hash)
                .or_default()
                .insert(row.part_no, row)
                .is_none(),
            "duplicate File active CAS part"
        );
    }
    let mut rows = BTreeMap::new();
    for (hash, parts) in parts {
        crate::cancel::check()?;
        let size = parts
            .values()
            .next()
            .context("empty File CAS row")?
            .data_size;
        let mut packed = Vec::new();
        for (ordinal, (number, row)) in parts.into_iter().enumerate() {
            crate::cancel::check()?;
            ensure!(
                number == u32::try_from(ordinal)? && row.data_size == size,
                "inconsistent File active CAS parts"
            );
            packed.try_reserve(row.binary.len())?;
            packed.extend(row.binary);
        }
        ensure!(
            u64::try_from(packed.len())? == size,
            "File active CAS length differs from DataSize"
        );
        // Only reachable rows enter an image, but their physical addresses
        // must remain exact; no row is renamed or borrowed from another DB.
        crate::mssql_dump::cas::validate_content_bytes(hash, &packed, &mut cas_check)?;
        rows.insert(hash, packed);
    }
    Ok(rows)
}

fn active_dialect(
    format: u32,
    requested: Option<InfobaseConfigSourceVersion>,
) -> Result<InfobaseConfigSourceVersion> {
    use ibcmd_schema::extension_registry::ExtensionCreationProfile as Profile;
    let observed = match Profile::from_storage_format(format)
        .context("unclassified File active extension CAS storage profile")?
    {
        Profile::V8327 => InfobaseConfigSourceVersion::V2_20,
        Profile::V851529 => InfobaseConfigSourceVersion::V2_21,
    };
    ensure!(
        requested.is_none_or(|version| version == observed),
        "requested source dialect differs from File active extension CAS storage profile"
    );
    Ok(observed)
}

fn active_file_image(
    root: CasHash,
    active: &BTreeMap<CasHash, Vec<u8>>,
    requested: Option<InfobaseConfigSourceVersion>,
) -> Result<(InfobaseConfigSourceVersion, StorageImage)> {
    let packed = active
        .get(&root)
        .context("File active extension CAS root is absent")?;
    crate::mssql_dump::cas::validate_content_bytes(root, packed, &mut cas_check)?;
    let manifest = CasManifest::decode_for_admission(packed, &mut cas_check)?;
    let version = active_dialect(manifest.identity().storage_format, requested)?;
    let mut reachable = manifest.referenced_hashes();
    reachable.insert(root);
    let mut rows = Vec::new();
    rows.try_reserve_exact(reachable.len())?;
    for hash in reachable {
        crate::cancel::check()?;
        let packed = active
            .get(&hash)
            .with_context(|| format!("missing File active CAS digest {hash}"))?;
        let mut owned = Vec::new();
        owned.try_reserve_exact(packed.len())?;
        for chunk in packed.chunks(8192) {
            crate::cancel::check()?;
            owned.extend_from_slice(chunk);
        }
        rows.push(CasStorageRow::new(hash, owned));
    }
    // The existing File-only resolver is deliberately 27-only for prepared
    // and adoption paths. The exact settled profile above selects the shared
    // complete graph decoder with its File storage origin; no broad profile
    // exemption is introduced.
    let origin = StorageOrigin::new(
        StorageProfileId::parse("storage:file-configcas")?,
        StorageProvenance::new(&format!("file:configcas-root:{root}"))?,
    );
    let image =
        ibcmd_mssql_extensions::cas::resolve_cas_storage_image_with_origin(root, rows, origin)?;
    Ok((version, image))
}

fn export_named_active(
    db_path: &Path,
    name: &str,
    output: &Path,
    version: InfobaseConfigSourceVersion,
) -> Result<StorageImageSourceExportReport> {
    let mut db = open_active_source(db_path)?;
    settled(&mut db)?;
    let roots = all_local_active_roots(&file_inventory(&mut db)?)?;
    let root = roots
        .iter()
        .find(|(stored, _)| stored == name)
        .map(|(_, root)| *root)
        .ok_or_else(|| MissingExtension(name.into()))?;
    let active = active_cas_rows(&mut db)?;
    let (version, image) = active_file_image(root, &active, Some(version))?;
    let base = crate::mssql_dump::file_extension_active_base_provider(&mut db)?;
    let result = atomic_output(
        output,
        || Ok(()),
        |(), payload| {
            let mut report = render_image(&image, payload, version, base)?;
            report.output_dir = output.to_owned();
            Ok(report)
        },
    );
    drop(db);
    result
}

pub(crate) fn export_all(
    db_path: &Path,
    output: &Path,
    requested: Option<InfobaseConfigSourceVersion>,
) -> Result<ExtensionBundleReport> {
    let mut db = open_active_source(db_path)?;
    settled(&mut db)?;
    let roots = all_local_active_roots(&file_inventory(&mut db)?)?;
    let result = write_bundle(output, |writer| {
        writer.register_names(roots.iter().map(|(name, _)| name.as_str()))?;
        if roots.is_empty() {
            return Ok(());
        }
        let active = active_cas_rows(&mut db)?;
        let base = crate::mssql_dump::file_extension_active_base_provider(&mut db)?;
        for (name, root) in &roots {
            crate::cancel::check()?;
            let (version, image) = active_file_image(*root, &active, requested)?;
            writer.write_image(name, &image, version, base.clone())?;
        }
        Ok(())
    });
    // The one locked File descriptor survives the final atomic publication.
    drop(db);
    result
}

fn resolve_file_cas_image(
    root: CasHash,
    rows: Vec<CasStorageRow>,
) -> Result<ibcmd_core::storage::StorageImage> {
    Ok(ibcmd_mssql_extensions::cas::resolve_file_cas_storage_image(
        root, rows,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_active_selection_allows_an_unrelated_distributed_flag_but_not_ambiguous_inventory() {
        use std::io::Read;
        let scratch = crate::test_scratch::TestScratch::new("file-active-selected-registry");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/file-infobase/extensions-8327/applied.1CD.gz");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture).unwrap())
            .read_to_end(&mut bytes)
            .unwrap();
        let path = scratch.join("1Cv8.1CD");
        fs::write(&path, bytes).unwrap();
        let mut db = FileDb::open(&path).unwrap();
        let rows = db.extension_registry_inventory().unwrap();
        let mut entries = Vec::new();
        for row in &rows {
            entries.push(
                NativeRegistryEntry::from_fields(
                    row.physical_id,
                    row.name.clone(),
                    i64::from(row.order),
                    i64::from(row.purpose),
                    i64::from(row.scope),
                    row.name == "ДругоеРасширение",
                    &row.zipped_info,
                )
                .unwrap(),
            );
        }
        let expected = rows
            .iter()
            .find(|row| row.name == "ТестРасширение")
            .unwrap();
        let root = CasHash::parse_hex(
            &crate::mssql_extensions::decode_file_extension_zipped_info(&expected.zipped_info)
                .unwrap()
                .active_cas_root,
        )
        .unwrap();
        assert_eq!(
            selected_active_root(&entries, "ТестРасширение").unwrap(),
            root
        );
        assert!(selected_active_root(&entries, "ДругоеРасширение").is_err());
        assert!(all_local_active_roots(&entries).is_err());
        assert!(
            selected_active_root(&entries, "Absent")
                .unwrap_err()
                .downcast_ref::<MissingExtension>()
                .is_some()
        );
        entries.push(entries[0].clone());
        assert!(selected_active_root(&entries, "ТестРасширение").is_err());
    }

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
    fn file_cas_refuses_unmeasured_storage_formats() {
        assert!(image(80327).is_ok());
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

    #[test]
    fn active_file_cas_dialect_requires_the_exact_proven_profile() {
        use InfobaseConfigSourceVersion as V;
        for (format, expected) in [(80327, V::V2_20), (80501, V::V2_21)] {
            assert_eq!(active_dialect(format, None).unwrap(), expected);
            assert_eq!(active_dialect(format, Some(expected)).unwrap(), expected);
            let wrong = if expected == V::V2_20 {
                V::V2_21
            } else {
                V::V2_20
            };
            assert!(active_dialect(format, Some(wrong)).is_err());
        }
        for format in [80324, 80500, 80502] {
            assert!(active_dialect(format, None).is_err());
        }
    }

    #[test]
    fn active_file_graph_validates_both_profiles_and_exact_file_origin() {
        use InfobaseConfigSourceVersion as V;
        for (format, version) in [(80327, V::V2_20), (80501, V::V2_21)] {
            let content = crate::module_blob::deflate_raw(b"clean-room payload").unwrap();
            let hash = CasHash::for_packed_bytes(&content);
            let id = "00000000-0000-0000-0000-000000000001";
            let text = format!(
                "{{0,{{216,0,{{{format},0}}}}}},\r\n{{2,{id},}},\r\n{{1,\"{id}\",{}}}",
                crate::module_blob::encode_base64(hash.as_bytes())
            );
            let packed = crate::module_blob::deflate_raw(text.as_bytes()).unwrap();
            let root = CasHash::for_packed_bytes(&packed);
            let mut active = BTreeMap::from([(root, packed), (hash, content)]);
            let (observed, image) = active_file_image(root, &active, Some(version)).unwrap();
            assert_eq!(observed, version);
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
            active.insert(hash, b"wrong packed bytes".to_vec());
            assert!(active_file_image(root, &active, Some(version)).is_err());
            active.remove(&hash);
            assert!(active_file_image(root, &active, Some(version)).is_err());
        }
    }
}
