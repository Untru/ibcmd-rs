//! Exact active File CAS capture on one held read descriptor.
use super::{
    ActiveArchive, CasPart, Version, all_digests, read_archive_for, require_no_dynamic,
    require_settled_schema, selected_digest,
};
use crate::{mssql_dump::cas::CasHash, mssql_extensions::inventory::NativeRegistryEntry};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_filedb::{Cell, ConfigRow, FileDb, Row, Table, WriteSession};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(super) fn capture(
    path: &Path,
    name: &str,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    let mut db = FileDb::open_source(path, || {
        crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
    })?;
    capture_on(&mut db, name, requested)
}

pub(super) fn capture_on(
    db: &mut FileDb,
    name: &str,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    let entries = settled_inventory(db)?;
    let root = selected_digest(&entries, name)?;
    let headers = db.config_headers("CONFIGCAS")?;
    read_file_archive(db, &headers, root, requested)
}

pub(super) fn capture_bundle(
    db: &mut FileDb,
    requested: Option<Version>,
    writer: &mut crate::dropin::extension_bundle::BundleWriter,
) -> Result<()> {
    let roots = all_digests(&settled_inventory(db)?)?;
    writer.register_names(roots.iter().map(|(name, _)| name.as_str()))?;
    if roots.is_empty() {
        return Ok(());
    }
    let base = crate::mssql_dump::extension::file_active_extension_base_provider(db)?;
    let headers = db.config_headers("CONFIGCAS")?;
    for (name, root) in roots {
        crate::cancel::check()?;
        let archive = read_file_archive(db, &headers, root, requested)?;
        writer.write_archive(&name, archive, base.clone(), "storage:file-configcas")?;
    }
    Ok(())
}

pub(in crate::dropin) fn settled_inventory(db: &mut FileDb) -> Result<Vec<NativeRegistryEntry>> {
    if let Some((pending, _)) = db.object_pending()? {
        ensure!(
            !pending && db.config_headers("CONFIGCASSAVE")?.is_empty(),
            "prepared configuration or extension stage must be resolved first"
        );
        for row in db.config_headers("PARAMS")? {
            require_no_dynamic(&row.file_name)?;
        }
        require_schemas(db, true)?;
    } else {
        require_settled_with_stage(db, false, true)?;
    }
    registry_entries(db)
}

fn registry_entries(db: &mut FileDb) -> Result<Vec<NativeRegistryEntry>> {
    let mut entries = Vec::new();
    for row in db.extension_registry_inventory_source()? {
        crate::cancel::check()?;
        entries.try_reserve(1)?;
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

pub(super) fn capture_object_export(
    db: &mut FileDb,
    name: &str,
    requested: Option<Version>,
) -> Result<(
    ActiveArchive,
    crate::mssql_dump::extension::BaseIndexProvider,
)> {
    ensure!(
        db.config_headers("CONFIGCASSAVE")?.is_empty(),
        "prepared configuration or extension stage must be resolved first"
    );
    for row in db.config_headers("PARAMS")? {
        require_no_dynamic(&row.file_name)?;
    }
    let zone = check_schemas(db, SchemaAccess::ObjectExport)?;
    let config = if zone {
        db.object_zone_descriptors()?
    } else {
        db.object_base_descriptors()?
    }
    .context("missing object configuration")?;
    ensure!(
        !config.pending,
        "prepared configuration or extension stage must be resolved first"
    );
    let root = selected_digest(&registry_entries(db)?, name)?;
    let headers = db.config_headers("CONFIGCAS")?;
    let archive = read_file_archive_for(db, &headers, root, requested, true)?;
    let base = crate::mssql_dump::extension::object_extension_base_provider(config)?;
    Ok((archive, base))
}

/// Common checked source access; the writer implements the same held read
/// contract, not a separate path-based reopen.
pub(in crate::dropin) trait HeldFileRead {
    fn table(&self, name: &str) -> Option<&Table>;
    fn rows(&mut self, name: &str) -> ibcmd_filedb::Result<Vec<Row>>;
    fn config_headers(&mut self, name: &str) -> ibcmd_filedb::Result<Vec<ConfigRow>>;
    fn config_rows_named(
        &mut self,
        name: &str,
        names: &BTreeSet<String>,
    ) -> ibcmd_filedb::Result<Vec<ConfigRow>>;
}

macro_rules! held_file_read {
    ($t:ty) => {
        impl HeldFileRead for $t {
            fn table(&self, name: &str) -> Option<&Table> {
                <$t>::table(self, name)
            }
            fn rows(&mut self, name: &str) -> ibcmd_filedb::Result<Vec<Row>> {
                <$t>::rows(self, name)
            }
            fn config_headers(&mut self, name: &str) -> ibcmd_filedb::Result<Vec<ConfigRow>> {
                <$t>::config_headers(self, name)
            }
            fn config_rows_named(
                &mut self,
                name: &str,
                names: &BTreeSet<String>,
            ) -> ibcmd_filedb::Result<Vec<ConfigRow>> {
                <$t>::config_rows_named(self, name, names)
            }
        }
    };
}
held_file_read!(FileDb);
held_file_read!(WriteSession);

pub(in crate::dropin) fn require_settled(db: &mut WriteSession) -> Result<()> {
    db.configuration_storage()?
        .require_classic_operation("Изменение расширения")?;
    require_settled_with_stage(db, false, false)
}

pub(in crate::dropin) fn require_settled_for_extension_delete(db: &mut WriteSession) -> Result<()> {
    db.configuration_storage()?
        .require_classic_operation("Удаление расширения")?;
    require_settled_with_stage(db, true, false)
}

fn require_settled_with_stage(
    db: &mut impl HeldFileRead,
    allow_extension_stage: bool,
    allow_extension_schema: bool,
) -> Result<()> {
    for table in ["CONFIGSAVE", "CONFIGCASSAVE"] {
        if allow_extension_stage && table == "CONFIGCASSAVE" {
            continue;
        }
        ensure!(
            db.config_headers(table)?.is_empty(),
            "prepared configuration or extension stage must be resolved first"
        );
    }
    for table in ["CONFIG", "PARAMS"] {
        for row in db.config_headers(table)? {
            require_no_dynamic(&row.file_name)?;
        }
    }
    require_schemas(db, allow_extension_schema)
}

pub(in crate::dropin) fn require_schemas(
    db: &mut impl HeldFileRead,
    allow_extension: bool,
) -> Result<()> {
    let access = if allow_extension {
        SchemaAccess::WithExtension
    } else {
        SchemaAccess::Main
    };
    check_schemas(db, access).map(|_| ())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SchemaAccess {
    Main,
    WithExtension,
    ObjectExport,
}

fn require_object_schema(
    status: i64,
    current: &[u8],
    created: &[u8],
    dropped: &[u8],
    published: Option<&[u8]>,
) -> Result<()> {
    use crate::restructure::storage::{EXTENDED_EMPTY_GENERATION, STATUS_IDLE};
    ensure!(
        status == STATUS_IDLE
            && created == EXTENDED_EMPTY_GENERATION
            && dropped == EXTENDED_EMPTY_GENERATION
            && published.is_none_or(|data| data == current),
        "unfinished or inconsistent active schema generation"
    );
    let schema = ibcmd_restructure::schema::DbSchema::parse_strict(current)?;
    ensure!(
        schema.generation().is_some() && !schema.is_empty(),
        "missing active object schema generation"
    );
    Ok(())
}

fn check_schemas(db: &mut impl HeldFileRead, access: SchemaAccess) -> Result<bool> {
    let schema = db
        .table("SCHEMASTORAGE")
        .context("missing active SchemaStorage")?;
    ensure!(
        schema.fields.iter().map(|f| f.name.as_str()).eq([
            "SCHEMAID",
            "STATUS",
            "CURRENTSCHEMA",
            "NEWGENCREATED",
            "NEWGENDROPPED"
        ]),
        "unclassified File schema layout"
    );
    let state = db.rows("SCHEMASTORAGE")?;
    let published = db.rows("DBSCHEMA")?;
    let [published] = published.as_slice() else {
        bail!("missing published File schema");
    };
    let [Cell::Binary(published)] = published.as_slice() else {
        bail!("unclassified published File schema");
    };
    let mut main = false;
    let mut extension = false;
    for row in &state {
        let [
            Cell::Number(id),
            Cell::Number(status),
            Cell::Binary(current),
            Cell::Binary(created),
            Cell::Binary(dropped),
        ] = row.as_slice()
        else {
            bail!("unclassified File schema generation")
        };
        match id.as_str() {
            "0" if !main && access == SchemaAccess::ObjectExport => {
                require_object_schema(status.parse()?, current, created, dropped, Some(published))?;
                main = true;
            }
            "1" if !extension && access == SchemaAccess::ObjectExport => {
                require_object_schema(status.parse()?, current, created, dropped, None)?;
                extension = true;
            }
            "0" if !main => {
                require_settled_schema(0, status.parse()?, current, created, dropped, published)?;
                main = true;
            }
            "1" if access == SchemaAccess::WithExtension && !extension => {
                super::require_settled_extension_schema(
                    1,
                    status.parse()?,
                    current,
                    created,
                    dropped,
                )?;
                ibcmd_restructure::schema::DbSchema::parse_strict(current)?;
                extension = true;
            }
            _ => bail!("unclassified File schema generation count"),
        }
    }
    ensure!(main, "missing main File schema");
    ensure!(
        db.rows("_EXTENSIONSRESTRUCTNGS")?.is_empty(),
        "unclassified next extension generation"
    );
    let services = db.rows("_EXTENSIONSRESTRUCT")?;
    ensure!(
        access != SchemaAccess::ObjectExport || !extension || !services.is_empty(),
        "missing active extension services"
    );
    if !services.is_empty() {
        ensure!(extension, "unclassified extension restructuring state");
        let registry = db.rows("_EXTENSIONSINFO")?;
        let [selected] = registry.as_slice() else {
            bail!("expected a single local File schema owner")
        };
        let Some(Cell::Binary(id)) = selected.first() else {
            bail!("missing File schema owner")
        };
        require_register_services(&services, id.as_slice().try_into()?)?;
    }
    Ok(extension)
}

#[test]
fn object_export_requires_matching_serial_schema_and_both_empty_markers() -> Result<()> {
    use crate::restructure::storage::EMPTY_GENERATION;
    let empty = b"\xef\xbb\xbf{0,\r\n{0},0}";
    let current = b"\xef\xbb\xbf{0,\r\n{1,\r\n{\"RefSInf83\",\"N\",83,\"\",{1,{\"PDInitialized\",0,{1,{\"L\",0,0,\"\",0}},\"\",0}},{0},{0},1,\"S\",{0},{0},\"\",0,0,{0}}},1}";
    require_object_schema(100, current, empty, empty, Some(current))?;
    require_object_schema(100, current, empty, empty, None)?;
    for (status, created, dropped) in [
        (200, empty.as_slice(), empty.as_slice()),
        (100, current, empty),
        (100, empty, current),
        (100, EMPTY_GENERATION, empty),
        (100, empty, EMPTY_GENERATION),
    ] {
        assert!(require_object_schema(status, current, created, dropped, None).is_err());
    }
    assert!(require_object_schema(100, current, empty, empty, Some(empty)).is_err());
    assert!(require_object_schema(100, EMPTY_GENERATION, empty, empty, None).is_err());
    assert!(require_object_schema(100, empty, empty, empty, None).is_err());
    Ok(())
}

// Unlike a pending generation, these rows remain after the platform has
// activated an owned register. A resource creates no new adopted identities.
fn require_register_services(rows: &[Row], id: [u8; 16]) -> Result<()> {
    use ibcmd_schema::extension_schema::FileRegisterServiceLayout as S;
    use uuid::Uuid;
    let owner = Uuid::parse_str(&crate::mssql_extension_stage::extension_namespace_prefix(
        id,
    ))?;
    let mut seen = BTreeSet::new();
    let registry = format!("\u{feff}{},\r\n{{1,{owner}}}", S::REGISTRY_CLASS);
    for row in rows {
        let [
            Cell::Binary(key),
            Cell::Binary(body),
            Cell::Number(value),
            Cell::Number(kind),
        ] = row.as_slice()
        else {
            bail!("unclassified File extension service row")
        };
        let key = Uuid::from_bytes_le(key.as_slice().try_into()?);
        ensure!(
            seen.insert(key) && kind == "0",
            "ambiguous File extension service"
        );
        if key == owner && value == "0" {
            ibcmd_restructure::extension_routing::IdentityMap::parse(body)?;
        } else {
            ensure!(
                match key.to_string().as_str() {
                    S::COUNTER => value == "1" && body.is_empty(),
                    S::REGISTRY => value == "0" && body == registry.as_bytes(),
                    S::EMPTY_DATA => value == "0" && body == S::EMPTY_BODY.as_bytes(),
                    _ => false,
                },
                "unclassified File extension service {key}"
            );
        }
    }
    ensure!(
        seen.len() == 4 && seen.contains(&owner),
        "incomplete File extension services"
    );
    Ok(())
}

#[test]
fn settled_register_services_require_the_installed_owner_and_complete_shape() -> Result<()> {
    use ibcmd_restructure::extension_routing::IdentityMap;
    use ibcmd_schema::extension_schema::FileRegisterServiceLayout as S;
    use uuid::Uuid;
    let id = [0x41; 16];
    let owner = Uuid::from_bytes(id);
    let row = |key: Uuid, body: Vec<u8>, value: &str| {
        vec![
            Cell::Binary(key.to_bytes_le().to_vec()),
            Cell::Binary(body),
            Cell::Number(value.into()),
            Cell::Number("0".into()),
        ]
    };
    let mut rows = vec![
        row(owner, IdentityMap::empty().to_bytes(), "0"),
        row(
            Uuid::parse_str(S::EMPTY_DATA)?,
            S::EMPTY_BODY.as_bytes().to_vec(),
            "0",
        ),
        row(
            Uuid::parse_str(S::REGISTRY)?,
            format!("\u{feff}{},\r\n{{1,{owner}}}", S::REGISTRY_CLASS).into_bytes(),
            "0",
        ),
        row(Uuid::parse_str(S::COUNTER)?, Vec::new(), "1"),
    ];
    require_register_services(&rows, id)?;
    assert!(require_register_services(&rows, [0x42; 16]).is_err());
    assert!(require_register_services(&rows[..3], id).is_err());
    rows[3] = rows[2].clone();
    assert!(require_register_services(&rows, id).is_err());
    Ok(())
}

pub(in crate::dropin) fn capture_graph(
    db: &mut impl HeldFileRead,
    root: CasHash,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    let headers = db.config_headers("CONFIGCAS")?;
    read_file_archive(db, &headers, root, requested)
}

pub(in crate::dropin) fn read_file_archive(
    db: &mut impl HeldFileRead,
    headers: &[ibcmd_filedb::ConfigRow],
    root: CasHash,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    read_file_archive_for(db, headers, root, requested, false)
}

fn read_file_archive_for(
    db: &mut impl HeldFileRead,
    headers: &[ibcmd_filedb::ConfigRow],
    root: CasHash,
    requested: Option<Version>,
    object_export: bool,
) -> Result<ActiveArchive> {
    read_archive_for(root, requested, object_export, |hashes| {
        let names = hashes
            .iter()
            .map(|hash| hash.to_hex())
            .collect::<BTreeSet<_>>();
        let mut expected = BTreeMap::new();
        for row in headers {
            crate::cancel::check()?;
            let folded = row.file_name.to_ascii_lowercase();
            if names.contains(&folded) {
                ensure!(
                    row.file_name == folded,
                    "ambiguous selected File CAS spelling"
                );
                ensure!(
                    expected
                        .insert(
                            (row.file_name.clone(), row.part_no),
                            (row.data_size, row.attributes)
                        )
                        .is_none(),
                    "duplicate physical File CAS part"
                );
            }
        }
        let mut found = BTreeMap::<CasHash, Vec<CasPart>>::new();
        for row in db.config_rows_named("CONFIGCAS", &names)? {
            crate::cancel::check()?;
            ensure!(
                expected.remove(&(row.file_name.clone(), row.part_no))
                    == Some((row.data_size, row.attributes)),
                "File CAS payload differs from held physical census"
            );
            let parts = found
                .entry(CasHash::parse_hex(&row.file_name)?)
                .or_default();
            parts.try_reserve(1)?;
            parts.push(CasPart {
                name: row.file_name,
                part: row.part_no,
                total: row.data_size,
                attributes: row.attributes,
                bytes: row.binary,
            });
        }
        ensure!(expected.is_empty(), "incomplete selected File CAS census");
        Ok(found)
    })
}
