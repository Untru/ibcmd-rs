//! File CAS capture on one held read descriptor.
mod stage;

use super::{
    ActiveArchive, CasPart, Version, all_digests, read_archive_for, require_no_dynamic,
    require_settled_schema, selected_digest,
};
use crate::{mssql_dump::cas::CasHash, mssql_extensions::inventory::NativeRegistryEntry};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_filedb::{Cell, ConfigRow, FileDb, Row, Table, WriteSession};
use ibcmd_restructure::extension_routing::FileLengthOwner;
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
        require_settled_with_stage(db, false, SchemaAccess::WithExtension)?;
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

pub(super) fn capture_classic_export(
    db: &mut FileDb,
    name: &str,
    requested: Option<Version>,
) -> Result<ActiveArchive> {
    let schemas = require_settled_with_stage(db, true, SchemaAccess::ClassicExport)?;
    if !db.config_headers("CONFIGCASSAVE")?.is_empty() {
        return stage::capture(db, name, requested, Version::V2_21, &schemas);
    }
    let root = selected_digest(&registry_entries(db)?, name)?;
    let archive = capture_graph(db, root, requested)?;
    schemas.verify_archive(db, &archive, None)?;
    Ok(archive)
}

pub(super) fn capture_object_export(
    db: &mut FileDb,
    name: &str,
    requested: Option<Version>,
) -> Result<(
    ActiveArchive,
    crate::mssql_dump::extension::BaseIndexProvider,
)> {
    for row in db.config_headers("PARAMS")? {
        require_no_dynamic(&row.file_name)?;
    }
    let schemas = check_schemas(db, SchemaAccess::ObjectExport)?;
    let predefined = schemas.base_predefined_name()?;
    let mut config = if schemas.extension {
        db.object_zone_descriptors_with_file(predefined.as_deref())?
    } else {
        db.object_base_descriptors()?
    }
    .context("missing object configuration")?;
    ensure!(
        !config.pending,
        "prepared configuration or extension stage must be resolved first"
    );
    let archive = if db.config_headers("CONFIGCASSAVE")?.is_empty() {
        let root = selected_digest(&registry_entries(db)?, name)?;
        let headers = db.config_headers("CONFIGCAS")?;
        let archive = read_file_archive_for(db, &headers, root, requested, true)?;
        let body = predefined.and_then(|name| config.rows.remove(&name));
        schemas.verify_archive(db, &archive, body)?;
        archive
    } else {
        stage::capture(db, name, requested, Version::V2_22, &schemas)?
    };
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
    require_settled_with_stage(db, false, SchemaAccess::Main).map(|_| ())
}

pub(in crate::dropin) fn require_settled_for_extension_delete(db: &mut WriteSession) -> Result<()> {
    db.configuration_storage()?
        .require_classic_operation("Удаление расширения")?;
    require_settled_with_stage(db, true, SchemaAccess::Main).map(|_| ())
}

fn require_settled_with_stage(
    db: &mut impl HeldFileRead,
    allow_extension_stage: bool,
    access: SchemaAccess,
) -> Result<FileSchemas> {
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
    check_schemas(db, access)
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
    ClassicExport,
    ObjectExport,
}

fn require_object_schema(
    status: i64,
    current: &[u8],
    created: &[u8],
    dropped: &[u8],
    published: Option<&[u8]>,
) -> Result<ibcmd_restructure::schema::DbSchema> {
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
    Ok(schema)
}

struct FileSchemas {
    extension: bool,
    lengths: Option<FileLengthOwner>,
}

fn classic_main_row(db: &mut FileDb, table: &str, name: &str) -> Result<Vec<u8>> {
    let mut rows = db.config_rows_named(table, &BTreeSet::from([name.to_owned()]))?;
    let row = rows
        .pop()
        .with_context(|| format!("missing main File {name}"))?;
    ensure!(
        rows.is_empty()
            && row.file_name == name
            && row.part_no == 0
            && row.attributes == 0
            && row.data_size == u64::try_from(row.binary.len())?,
        "unclassified main {name} framing"
    );
    Ok(row.binary)
}

impl FileSchemas {
    fn base_predefined_name(&self) -> Result<Option<String>> {
        use ibcmd_metadata_model::metadata_model::bodies_predefined::predefined_suffix;
        let Some(owner) = self
            .lengths
            .as_ref()
            .filter(|owner| owner.predefined_delta.is_some())
        else {
            return Ok(None);
        };
        let suffix = predefined_suffix(owner.class).context("unknown predefined body")?;
        Ok(Some(format!("{}.{suffix}", owner.base)))
    }

    fn verify_archive(
        &self,
        db: &mut FileDb,
        archive: &ActiveArchive,
        object_body: Option<Vec<u8>>,
    ) -> Result<()> {
        if let Some(owner) = &self.lengths {
            let (bytes, base) = if archive.version == Version::V2_22 {
                (db.object_zone_db_names()?, object_body)
            } else {
                let book = classic_main_row(db, "PARAMS", "DBNames")?;
                let base = self
                    .base_predefined_name()?
                    .map(|name| classic_main_row(db, "CONFIG", &name))
                    .transpose()?;
                (
                    ibcmd_restructure::configuration_service::inflate_complete_row(&book)?,
                    base,
                )
            };
            owner.verify_base(&ibcmd_restructure::names::DbNames::parse_strict(&bytes)?)?;
            crate::mssql_dump::extension::verify_file_length_owner(
                &archive.rows,
                owner,
                base.as_deref(),
            )?;
        }
        Ok(())
    }
}

fn check_schemas(db: &mut impl HeldFileRead, access: SchemaAccess) -> Result<FileSchemas> {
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
    let mut extension = None;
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
            "1" if extension.is_none() && access == SchemaAccess::ObjectExport => {
                extension = Some(require_object_schema(
                    status.parse()?,
                    current,
                    created,
                    dropped,
                    None,
                )?);
            }
            "0" if !main => {
                require_settled_schema(0, status.parse()?, current, created, dropped, published)?;
                main = true;
            }
            "1" if access != SchemaAccess::Main && extension.is_none() => {
                super::require_settled_extension_schema(
                    1,
                    status.parse()?,
                    current,
                    created,
                    dropped,
                )?;
                let parsed = ibcmd_restructure::schema::DbSchema::parse_strict(current)?;
                ensure!(
                    access != SchemaAccess::ClassicExport || parsed.generation().is_none(),
                    "unexpected serial on classic extension schema"
                );
                extension = Some(parsed);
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
        access != SchemaAccess::ObjectExport || extension.is_none() || !services.is_empty(),
        "missing active extension services"
    );
    let lengths = if services.is_empty() {
        None
    } else {
        let current = extension
            .as_ref()
            .context("unclassified extension restructuring state")?;
        let registry = db.rows("_EXTENSIONSINFO")?;
        let [selected] = registry.as_slice() else {
            bail!("expected a single local File schema owner")
        };
        let Some(Cell::Binary(id)) = selected.first() else {
            bail!("missing File schema owner")
        };
        let lengths = matches!(
            access,
            SchemaAccess::ClassicExport | SchemaAccess::ObjectExport
        )
        .then_some(current);
        require_services(&services, id.as_slice().try_into()?, lengths)?
    };
    Ok(FileSchemas {
        extension: extension.is_some(),
        lengths,
    })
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
// activated an owned register or a change to an adopted object's lengths.
fn require_services(
    rows: &[Row],
    id: [u8; 16],
    lengths: Option<&ibcmd_restructure::schema::DbSchema>,
) -> Result<Option<FileLengthOwner>> {
    use ibcmd_schema::extension_schema::FileRegisterServiceLayout as S;
    use uuid::Uuid;
    let owner = Uuid::parse_str(&crate::mssql_extension_stage::extension_namespace_prefix(
        id,
    ))?;
    ensure!(
        !owner.is_nil()
            && !matches!(
                owner.to_string().as_str(),
                S::COUNTER | S::REGISTRY | S::EMPTY_DATA
            ),
        "invalid File extension service owner"
    );
    let mut seen = BTreeSet::new();
    let mut mapping = None;
    let mut delta = None;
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
            mapping = Some(body.as_slice());
        } else {
            ensure!(
                match key.to_string().as_str() {
                    S::COUNTER => value == "1" && body.is_empty(),
                    S::REGISTRY => value == "0" && body == registry.as_bytes(),
                    S::EMPTY_DATA => value == "0" && body == S::EMPTY_BODY.as_bytes(),
                    _ if lengths.is_some() && value == "0" && delta.is_none() => {
                        delta = Some((key, body.as_slice()));
                        true
                    }
                    _ => false,
                },
                "unclassified File extension service {key}"
            );
        }
    }
    let mapping = mapping.context("missing File extension identity map")?;
    ensure!(
        seen.len() == 4
            && seen.contains(&Uuid::parse_str(S::COUNTER)?)
            && seen.contains(&Uuid::parse_str(S::EMPTY_DATA)?),
        "incomplete File extension services"
    );
    use ibcmd_restructure::extension_routing::IdentityMap;
    if let Some((key, body)) = delta {
        IdentityMap::verify_file_lengths(mapping, owner, key, body, lengths.context("schema")?)
            .map(Some)
    } else {
        ensure!(
            lengths.is_none_or(|schema| schema.generation().is_none()),
            "unclassified object-store extension services"
        );
        IdentityMap::parse(mapping)?;
        Ok(None)
    }
}

#[test]
fn length_services_bind_the_base_mapping_owner_and_published_width() -> Result<()> {
    use ibcmd_restructure::{extension_routing::IdentityMap, schema::DbSchema};
    use ibcmd_schema::extension_schema::FileRegisterServiceLayout as S;
    use uuid::Uuid;

    let id = [0x41; 16];
    let owner = Uuid::from_bytes(id);
    let base = Uuid::parse_str("c8ee53eb-ddd9-5acd-a07e-0ef94fdf6a50")?;
    let mut map = IdentityMap::empty();
    map.add_adoption(
        Uuid::parse_str("fe87cad8-b9d5-5f0e-8253-3117ee178bd8")?,
        base,
    )?;
    let row = |key: Uuid, body: Vec<u8>, value: &str| {
        vec![
            Cell::Binary(key.to_bytes_le().to_vec()),
            Cell::Binary(body),
            Cell::Number(value.into()),
            Cell::Number("0".into()),
        ]
    };
    let delta = format!(
        "\u{feff}9f90fecc-08d6-4f99-acd9-02ea4c3c112d,\r\n{{1,\r\n{{{owner},abcb87fd-95a9-43b1-900b-60e9eeb1acdd,\r\n{{2,\r\n{{45e46cbc-3e24-4165-8b7b-cc98a6f80211,0}},\r\n{{21c53e09-8950-4b5e-a6a0-1054f1bbc274,0}}\r\n}},\r\n{{0}},\r\n{{0}},\r\n{{1,\r\n{{490eb6bd-24c4-4943-82aa-d0c4b666861b,\r\n{{\"N\",12}}\r\n}}\r\n}}\r\n}},\r\n{{0}}\r\n}}"
    );
    let mut rows = vec![
        row(Uuid::parse_str(S::COUNTER)?, Vec::new(), "1"),
        row(base, delta.as_bytes().to_vec(), "0"),
        row(owner, map.to_bytes(), "0"),
        row(
            Uuid::parse_str(S::EMPTY_DATA)?,
            S::EMPTY_BODY.as_bytes().to_vec(),
            "0",
        ),
    ];
    let table = r#"{"Document59","N",59,"",{1,{"Number",0,{1,{"S",2147483660,0,"",0}},"",0}},{0},{0},1,"R",{0},{0},"",0,0"#;
    let schema = DbSchema::parse_strict(format!("{{0,{{1,{table}}}}}}}").as_bytes())?;
    let binding =
        require_services(&rows, id, Some(&schema))?.context("missing document service")?;
    let book = |class: &str| {
        ibcmd_restructure::names::DbNames::parse_strict(
            format!(r#"{{59,{{1,{{{base},"{class}",59}}}}}}"#).as_bytes(),
        )
    };
    binding.verify_base(&book("Document")?)?;
    assert!(binding.verify_base(&book("Reference")?).is_err());
    assert!(require_services(&rows, id, None).is_err());
    let serial = DbSchema::parse_strict(format!("{{0,{{1,{table},{{0}}}}}},1}}").as_bytes())?;
    assert!(require_services(&rows, id, Some(&serial)).is_err());
    let mut register = rows.clone();
    register[1] = row(
        Uuid::parse_str(S::REGISTRY)?,
        format!("\u{feff}{},\r\n{{1,{owner}}}", S::REGISTRY_CLASS).into_bytes(),
        "0",
    );
    assert!(require_services(&register, id, Some(&serial)).is_err());
    let mut bytes = map.to_bytes();
    bytes.truncate(bytes.len() - 3);
    bytes.extend_from_slice(b",0}");
    rows[2] = row(owner, bytes, "0");
    assert!(require_services(&rows, id, Some(&serial))?.is_some());
    rows[1] = row(base, delta.replace(",12}", ",13}").into_bytes(), "0");
    assert!(require_services(&rows, id, Some(&serial)).is_err());
    rows[1] = row(Uuid::from_bytes([0x42; 16]), delta.into_bytes(), "0");
    assert!(require_services(&rows, id, Some(&serial)).is_err());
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
    assert!(require_services(&rows, id, None)?.is_none());
    assert!(require_services(&rows, [0x42; 16], None).is_err());
    assert!(require_services(&rows[..3], id, None).is_err());
    rows[3] = rows[2].clone();
    assert!(require_services(&rows, id, None).is_err());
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
