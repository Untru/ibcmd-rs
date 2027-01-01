//! Read-only first-install prerequisite. A complete authoring artifact and
//! stable registry observation do not establish a new persistent lifecycle.
use super::{
    extension_bundle::validate_name,
    extension_bundle_import::{Archive, source::SourceCfe},
    extension_output::{SourceTree, TreeWitness, with_private_payload},
    extension_query::{ClientReadSession, mssql_inventory, postgres_inventory},
    extension_save::{
        cas_digest,
        file::{read_file_archive, settled_inventory},
        read_archive,
        sql::{mssql_layout, mssql_parts, mssql_settled, pg_layout, pg_parts, pg_settled},
    },
    generation_id::with_mssql_extension_stage_reader,
    parse::Common,
};
use crate::{
    cli::ExtensionFirstInstallCheckArgs,
    legacy_version::InfobaseConfigSourceVersion as Version,
    metadata_model::xml::MetadataXml,
    mssql_dump::{
        FileSink, PostgresMetadataReader, cas::CasManifest, config_check,
        config_save::MssqlGenerationCounts, extension::validate_cfe_root_descriptor,
        read_postgres_active_extension,
    },
    mssql_extension_stage::extension_namespace_prefix,
    mssql_extensions::inventory::local_stage_members,
    mssql_platform_profile::MssqlNativePlatformProfile,
};
use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use ibcmd_core::storage::StoragePatchOutcome;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct FirstInstallReport {
    schema_version: u32,
    read_only: bool,
    publication_supported: bool,
    publication_blocker: &'static str,
    requested_platform_profile: String,
    xml_source_version: String,
    runtime_build_verified: bool,
    configuration_id: String,
    storage_format: u32,
    graph_rows: usize,
    packed_bytes: u64,
    pub warnings: Vec<String>,
    strict_source_verified: bool,
    supplied_main_source_context: bool,
    name: Option<String>,
    version: Option<String>,
    registry: Option<RegistryObservation>,
}

#[derive(Debug, Serialize)]
struct RegistryObservation {
    backend: &'static str,
    held_ordinary_inventory_verified: bool,
    idle_generation_verified: bool,
    rows: usize,
    proposed_registry_id_checked: bool,
    /// This is a read-only observation, not future transaction custody.
    target_base_source_bound: bool,
}

struct AuthoredIdentity {
    configuration_id: Uuid,
    name: String,
    version: String,
}

fn validated_root(archive: &Archive) -> Result<Uuid> {
    let identity = archive.manifest.identity().configuration_id;
    let name = identity.hyphenated().to_string();
    validate_cfe_root_descriptor(
        archive
            .rows
            .get(&name)
            .context("missing CFE Configuration row")?,
        &name,
    )?;
    Ok(identity)
}

fn source_identity(path: &Path, archive: &Archive) -> Result<AuthoredIdentity> {
    let bytes = std::fs::read(path.join("Configuration.xml"))?;
    let document = MetadataXml::parse(&bytes)?;
    let root = document.object()?;
    let id = Uuid::parse_str(
        root.attr("uuid")
            .context("missing source Configuration UUID")?,
    )?;
    ensure!(
        root.name == "Configuration"
            && document.version() == Some(archive.version.as_str())
            && id == validated_root(archive)?,
        "source Configuration identity or profile differs from the CFE graph"
    );
    let properties = root
        .child("Properties")
        .context("missing extension properties")?;
    ensure!(
        properties.child("ConfigurationExtensionPurpose").is_some(),
        "source is not an extension"
    );
    let name = properties
        .child_text("Name")
        .context("missing extension Name")?
        .to_owned();
    validate_name(&name)?;
    ensure!(name.encode_utf16().count() <= ibcmd_schema::extension_registry::SqlExtensionStorageLayout::EXTENSION_NAME_UTF16_UNITS, "unclassified initial extension name");
    let version = properties
        .child_text("Version")
        .context("missing authored extension Version")?
        .to_owned();
    ensure!(
        !version.trim().is_empty() && !version.chars().any(char::is_control),
        "first-install source requires a maintained Version"
    );
    Ok(AuthoredIdentity {
        configuration_id: id,
        name,
        version,
    })
}

/// Shared source/graph compiler for first-install diagnostics and verified
/// standalone CFE output; neither path infers a main configuration context.
pub(super) fn compile_tree(
    root: &Path,
    base: Option<&Path>,
    dialect: Version,
    scratch: &Path,
) -> Result<Archive> {
    let compilation =
        crate::extension::build::patch_with_context_in(root, dialect, base, None, Some(scratch))?;
    let mut entries = Vec::new();
    entries.try_reserve_exact(compilation.patch.len())?;
    for entry in compilation.patch.into_entries() {
        crate::cancel::check()?;
        let (target, outcome) = entry.into_parts();
        ensure!(
            target.multipart().part_index() == 0 && target.multipart().part_count() == 1,
            "authored extension compilation has unclassified multipart entries"
        );
        let StoragePatchOutcome::Compiled(payload) = outcome else {
            anyhow::bail!("incomplete authored extension compilation")
        };
        entries.push((target.key().as_str().to_owned(), payload.into_bytes()));
    }
    let mut archive = Archive::admit_requested(entries, Some(dialect))?;
    archive.warnings = compilation
        .warnings
        .into_iter()
        .filter(|issue| issue.code == "form_handler_dropped")
        .map(|issue| issue.message)
        .collect();
    Ok(archive)
}

pub(super) fn verify_authored_identity(path: &Path, archive: &Archive) -> Result<()> {
    source_identity(path, archive).map(|_| ())
}

fn verify_cfe_source(
    archive: &Archive,
    root: &Path,
    base: Option<&Path>,
    scratch: &Path,
) -> Result<()> {
    let context = base
        .map(|path| crate::extension::base_context::read(path, archive.version))
        .transpose()?;
    let stage = crate::mssql::empty_stage::prepare_empty_stage_with_base(
        root,
        Some(archive.version.as_str()),
        context.as_ref(),
        None,
    )?;
    ensure!(stage.context.extension, "source is not an extension");
    ensure!(
        stage.preparation_failures.is_empty(),
        "cannot prepare inherited form layouts:\n{}",
        stage
            .preparation_failures
            .iter()
            .map(|failure| format!("{}: {}", failure.source, failure.error))
            .collect::<Vec<_>>()
            .join("\n")
    );
    crate::extension::build::verify_source(
        root,
        &archive.rows,
        archive.version,
        context.as_ref(),
        &stage.context.descriptors,
        &Default::default(),
        &stage.projected_forms,
        Some(scratch),
    )
}

/// Compare the strict held-source rendering directly to the sealed input
/// bytes. The optional generation inventory is not an authoring input.
struct MainSourceSink {
    output_root: PathBuf,
    remaining: Mutex<BTreeMap<PathBuf, (u64, [u8; 32])>>,
}

impl MainSourceSink {
    fn new(output_root: PathBuf, source: &TreeWitness) -> Self {
        let mut expected = source.file_digests();
        expected.remove(Path::new("ConfigDumpInfo.xml"));
        Self {
            output_root,
            remaining: Mutex::new(expected),
        }
    }

    fn finish(&self) -> Result<()> {
        let remaining = self
            .remaining
            .lock()
            .map_err(|_| anyhow::anyhow!("main source comparison sink poisoned"))?;
        ensure!(
            remaining.is_empty(),
            "main reference source contains a file absent from active metadata: {}",
            remaining
                .keys()
                .next()
                .context("missing main source comparison receipt")?
                .display()
        );
        Ok(())
    }
}

impl FileSink for MainSourceSink {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        crate::cancel::check()?;
        let relative = path.strip_prefix(&self.output_root)?;
        if relative == Path::new("ConfigDumpInfo.xml") {
            return Ok(());
        }
        // FileSink receives the raw editor/module bytes. The actual source
        // folder writer projects BSL to BOM+CRLF; compare that representation
        // to the sealed bytes without normalizing the supplied source.
        let bytes = if relative.extension().is_some_and(|ext| ext == "bsl") {
            Cow::Owned(crate::mssql_dump::native_module_file_bytes(bytes))
        } else {
            Cow::Borrowed(bytes)
        };
        let digest: [u8; 32] = Sha256::digest(bytes.as_ref()).into();
        let expected = self
            .remaining
            .lock()
            .map_err(|_| anyhow::anyhow!("main source comparison sink poisoned"))?
            .remove(relative);
        ensure!(
            expected == Some((u64::try_from(bytes.len())?, digest)),
            "active main source differs from the supplied reference source at {}",
            relative.display()
        );
        Ok(())
    }
}

fn check_candidate_id(id: Option<Uuid>, config: Uuid) -> Result<()> {
    if let Some(id) = id {
        ensure!(
            id != config
                && !id.is_nil()
                && id.get_variant() == uuid::Variant::RFC4122
                && id.get_version_num() == 4,
            "proposed registry UUID must be distinct from Configuration UUID and an RFC4122 v4 identity"
        );
    }
    Ok(())
}

pub(super) struct RegistryIdentity {
    name: String,
    id: Uuid,
    configuration_id: Uuid,
}

fn verify_registry(
    members: &[RegistryIdentity],
    candidate: &AuthoredIdentity,
    proposed: Option<Uuid>,
) -> Result<()> {
    check_candidate_id(proposed, candidate.configuration_id)?;
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut configs = BTreeSet::new();
    for member in members {
        crate::cancel::check()?;
        validate_name(&member.name)?;
        ensure!(
            !member.id.is_nil()
                && !member.configuration_id.is_nil()
                && names.insert(member.name.to_lowercase())
                && ids.insert(member.id)
                && configs.insert(member.configuration_id),
            "ambiguous existing extension identity census"
        );
        ensure!(
            member.name.to_lowercase() != candidate.name.to_lowercase(),
            "extension name is already registered"
        );
        ensure!(
            member.configuration_id != candidate.configuration_id,
            "extension Configuration UUID is already registered"
        );
        ensure!(
            proposed != Some(member.id),
            "proposed physical registry UUID is already registered"
        );
    }
    Ok(())
}

fn member(
    name: String,
    id: [u8; 16],
    archive: super::extension_save::ActiveArchive,
) -> Result<RegistryIdentity> {
    let manifest = CasManifest::decode_source(
        archive
            .rows
            .get("configinfo")
            .context("missing held existing manifest")?,
    )?;
    let configuration_id = manifest.identity().configuration_id;
    let key = configuration_id.to_string();
    validate_cfe_root_descriptor(
        archive
            .rows
            .get(&key)
            .context("missing held Configuration row")?,
        &key,
    )?;
    Ok(RegistryIdentity {
        name,
        id: Uuid::parse_str(&extension_namespace_prefix(id))?,
        configuration_id,
    })
}

fn held_inventory(
    common: &Common,
    version: Version,
    base: Option<&SourceTree>,
) -> Result<(&'static str, Vec<RegistryIdentity>)> {
    let connection = super::postgres_apply::resolve(common)?;
    let (backend, rows, active) = if let Some(path) = &connection.file_infobase {
        let mut db = ibcmd_filedb::FileDb::open_source(path, || {
            crate::cancel::check().map_err(|error| ibcmd_filedb::Error::Refused(error.to_string()))
        })?;
        let inventory = local_stage_members(&settled_inventory(&mut db)?)?;
        let headers = db.config_headers("CONFIGCAS")?;
        let rows = inventory
            .into_iter()
            .map(|(name, id, root)| {
                member(
                    name,
                    id,
                    read_file_archive(&mut db, &headers, cas_digest(root)?, Some(version))?,
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let active = base
            .map(|_| config_check::capture_settled_file(&mut db))
            .transpose()?;
        ("File", rows, active)
    } else if let Some(target) = connection.postgres()? {
        let (rows, active) = if base.is_some() {
            read_postgres_active_extension(&target, |reader| {
                let rows = postgres_registry_on(reader, version)?;
                let active = reader.settled_extension_main()?;
                Ok((rows, Some(active)))
            })?
        } else {
            (postgres_registry(&target, version)?, None)
        };
        ("PostgreSQL", rows, active)
    } else {
        crate::infobase::ensure_mssql(&connection.dbms)?;
        let (rows, active) =
            with_mssql_extension_stage_reader(common, &connection, |sql, counts| {
                let rows = mssql_registry(sql, counts, version)?;
                let active = base
                    .map(|_| {
                        config_check::capture_settled_mssql(
                            sql,
                            &connection.db_name,
                            MssqlGenerationCounts {
                                config: counts["Config"],
                                configsave: counts["ConfigSave"],
                            },
                        )
                    })
                    .transpose()?;
                Ok((rows, active))
            })?;
        ("MSSQLServer", rows, active)
    };
    if let Some(base) = base {
        let output_root = PathBuf::from("first-install-main-binding");
        let sink = Arc::new(MainSourceSink::new(output_root.clone(), &base.witness));
        let args = crate::infobase::dump_args(
            &connection,
            None,
            None,
            common.trust_server_certificate,
            common.db_pwd_env.as_deref().unwrap_or("IBCMD_DB_PSW"),
            output_root,
            Vec::new(),
            version,
        );
        active
            .context("missing held active main source")?
            .verify_main_source(args, version, sink.clone())?;
        sink.finish()?;
    }
    Ok((backend, rows))
}

pub(super) fn postgres_registry(
    target: &crate::sql::postgres::PgTarget,
    version: Version,
) -> Result<Vec<RegistryIdentity>> {
    read_postgres_active_extension(target, |reader| postgres_registry_on(reader, version))
}

fn postgres_registry_on(
    reader: &mut PostgresMetadataReader<'_>,
    version: Version,
) -> Result<Vec<RegistryIdentity>> {
    pg_layout(reader)?;
    pg_settled(reader)?;
    local_stage_members(&postgres_inventory(reader)?)?
        .into_iter()
        .map(|(name, id, root)| {
            member(
                name,
                id,
                read_archive(cas_digest(root)?, Some(version), |hashes| {
                    hashes
                        .iter()
                        .map(|&hash| Ok((hash, pg_parts(reader, hash)?)))
                        .collect::<Result<BTreeMap<_, _>>>()
                })?,
            )
        })
        .collect::<Result<Vec<_>>>()
}

pub(super) fn mssql_registry(
    sql: &crate::sql::SqlExec,
    counts: &BTreeMap<&'static str, u64>,
    version: Version,
) -> Result<Vec<RegistryIdentity>> {
    let client = sql
        .client()
        .context("held ordinary SQL reader unavailable")?;
    let mut reader = ClientReadSession(client);
    mssql_layout(&mut reader)?;
    mssql_settled(&mut reader, counts)?;
    local_stage_members(&mssql_inventory(
        sql,
        counts["_ExtensionsInfo"],
        counts["_ExtensionsInfoNGS"],
    )?)?
    .into_iter()
    .map(|(name, id, root)| {
        member(
            name,
            id,
            read_archive(cas_digest(root)?, Some(version), |hashes| {
                hashes
                    .iter()
                    .map(|&hash| Ok((hash, mssql_parts(&mut reader, hash, counts["ConfigCAS"])?)))
                    .collect::<Result<BTreeMap<_, _>>>()
            })?,
        )
    })
    .collect::<Result<Vec<_>>>()
}

pub fn check(args: &ExtensionFirstInstallCheckArgs) -> Result<FirstInstallReport> {
    let _engine = ibcmd_cancel::engine();
    ensure!(
        !args.trust_server_certificate
            || (args.db_name.is_some()
                && args
                    .dbms
                    .as_deref()
                    .is_some_and(|backend| backend.eq_ignore_ascii_case("MSSQLServer"))),
        "--trust-server-certificate requires an explicit MSSQL target"
    );
    let profile = MssqlNativePlatformProfile::from_str(&args.platform_profile, false)
        .map_err(anyhow::Error::msg)?;
    ensure!(
        matches!(
            profile,
            MssqlNativePlatformProfile::Platform8_3_27_2214
                | MssqlNativePlatformProfile::Platform8_5_1_1150
                | MssqlNativePlatformProfile::Platform8_5_1_1529
        ),
        "unmeasured exact first-install diagnostic profile"
    );
    let bundled = profile.effective_profile()?;
    let build = bundled
        .platform_build
        .context("missing bundled exact build")?;
    ensure!(
        build.declared_by == bundled.id && profile.id() == format!("platform-{}", build.value),
        "bundled profile exact build differs"
    );
    let platform = crate::platform::parse(&build.value.to_string())?;
    let dialect = platform.xml_version();
    let mut input = args.cfe.as_deref().map(SourceCfe::open).transpose()?;
    let provided = input
        .as_mut()
        .map(|source| source.decode_requested(Some(dialect)))
        .transpose()?;
    let source = args
        .source_dir
        .as_deref()
        .map(SourceTree::open)
        .transpose()?;
    let base = args
        .base_source
        .as_deref()
        .map(SourceTree::open)
        .transpose()?;
    ensure!(
        source.is_some() || provided.is_some(),
        "first-install check needs --cfe or --source-dir"
    );
    ensure!(
        source.is_some() || base.is_none(),
        "main source context requires an extension source tree"
    );
    if let Some(source) = &source {
        let parent = args
            .temp
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .canonicalize()?;
        ensure!(
            !parent.starts_with(source.root.canonicalize()?),
            "scratch parent may not lie inside extension source"
        );
        if let Some(base) = &base {
            ensure!(
                !parent.starts_with(base.root.canonicalize()?),
                "scratch parent may not lie inside main reference source"
            );
        }
    }
    let (archive, authored) = if let Some(source) = &source {
        with_private_payload(args.temp.as_deref(), |scratch| {
            let tree = scratch.join("source");
            source.copy(&tree)?;
            let main = scratch.join("base");
            if let Some(base) = &base {
                base.copy(&main)?;
            }
            let main = base.as_ref().map(|_| main.as_path());
            let archive = if let Some(archive) = provided {
                verify_cfe_source(&archive, &tree, main, scratch)?;
                archive
            } else {
                compile_tree(&tree, main, dialect, scratch)?
            };
            let identity = source_identity(&tree, &archive)?;
            source.verify()?;
            if let Some(base) = &base {
                base.verify()?;
            }
            Ok((archive, Some(identity)))
        })?
    } else {
        (provided.context("missing CFE")?, None)
    };
    let configuration_id = validated_root(&archive)?;
    check_candidate_id(args.proposed_registry_id, configuration_id)?;
    let has_target = args.db_path.is_some() || args.db_name.is_some();
    let registry = if has_target {
        let identity = authored
            .as_ref()
            .context("registry observation requires verified extension source identity")?;
        ensure!(
            args.db_path.is_none() || args.db_name.is_none(),
            "ambiguous diagnostic target"
        );
        if args.db_name.is_some() {
            ensure!(
                args.db_server.is_some() && args.dbms.is_some(),
                "explicit SQL target and backend required"
            );
        }
        let common = Common {
            platform: Some(platform),
            db_path: args.db_path.clone(),
            db_name: args.db_name.clone(),
            dbms: args.dbms.clone(),
            db_server: args.db_server.clone(),
            db_user: args.db_user.clone(),
            db_pwd_env: args.db_pwd_env.clone(),
            trust_server_certificate: args.trust_server_certificate,
            ..Default::default()
        };
        let (backend, inventory) = held_inventory(&common, dialect, base.as_ref())?;
        verify_registry(&inventory, identity, args.proposed_registry_id)?;
        Some(RegistryObservation {
            backend,
            held_ordinary_inventory_verified: true,
            idle_generation_verified: true,
            rows: inventory.len(),
            proposed_registry_id_checked: args.proposed_registry_id.is_some(),
            target_base_source_bound: base.is_some(),
        })
    } else {
        ensure!(
            args.proposed_registry_id.is_none(),
            "registry UUID collision check requires an explicit target"
        );
        None
    };
    if let Some(input) = &mut input {
        input.verify()?;
    }
    if let Some(source) = &source {
        source.verify()?;
    }
    if let Some(base) = &base {
        base.verify()?;
    }
    let packed_bytes = archive.rows.values().try_fold(0u64, |total, bytes| {
        total
            .checked_add(u64::try_from(bytes.len())?)
            .context("packed extension size overflow")
    })?;
    let blocker = if archive.manifest.identity().descriptor.is_empty() {
        "read-only preflight does not verify the build or hold an exclusive publication transaction"
    } else {
        "opaque initial manifest identity descriptor has no admitted persistent installation lifecycle"
    };
    Ok(FirstInstallReport {
        schema_version: 1,
        read_only: true,
        publication_supported: false,
        publication_blocker: blocker,
        requested_platform_profile: profile.id().into(),
        xml_source_version: dialect.as_str().to_owned(),
        runtime_build_verified: false,
        configuration_id: configuration_id.to_string(),
        storage_format: archive.manifest.identity().storage_format,
        graph_rows: archive.rows.len(),
        packed_bytes,
        warnings: archive.warnings,
        strict_source_verified: authored.is_some(),
        supplied_main_source_context: base.is_some(),
        name: authored.as_ref().map(|identity| identity.name.clone()),
        version: authored.map(|identity| identity.version),
        registry,
    })
}

pub(super) struct FirstSqlCandidate {
    pub version: String,
    pub purpose: i64,
}

/// Read registration properties from the verified projection, never from
/// a user-selected directory name or a staged physical prefix.
pub(super) fn first_sql_candidate(
    archive: &Archive,
    source: &Path,
    name: &str,
    registry_id: Uuid,
) -> Result<FirstSqlCandidate> {
    let manifest = archive.manifest.identity();
    ensure!(
        archive.version == Version::V2_20
            && manifest.storage_format
                == ibcmd_schema::extension_registry::SqlExtensionStorageLayout::SOURCE_8327_FORMAT
            && manifest.descriptor.is_empty(),
        "first SQL installation requires an unsigned 8.3.27 extension"
    );
    let identity = source_identity(source, archive)?;
    check_candidate_id(Some(registry_id), identity.configuration_id)?;
    ensure!(
        identity.name == name && identity.version.len() <= u8::MAX as usize,
        "first SQL installation requires the requested extension name and a counted Version"
    );
    let config = MetadataXml::parse(&std::fs::read(source.join("Configuration.xml"))?)?;
    let purpose = match config
        .object()?
        .path(&["Properties", "ConfigurationExtensionPurpose"])
        .map(|element| element.text.trim())
    {
        Some("Customization") => 1,
        Some("AddOn") => 2,
        _ => anyhow::bail!("unmeasured extension purpose for first installation"),
    };
    Ok(FirstSqlCandidate {
        version: identity.version,
        purpose,
    })
}

#[cfg(test)]
mod tests {
    use super::super::extension_output::seal_tree;
    use super::*;
    use crate::test_scratch::TestScratch;
    use std::fs;

    fn args(profile: &str) -> ExtensionFirstInstallCheckArgs {
        ExtensionFirstInstallCheckArgs {
            platform_profile: profile.into(),
            cfe: None,
            source_dir: None,
            base_source: None,
            db_path: None,
            db_name: None,
            dbms: None,
            db_server: None,
            db_user: None,
            db_pwd_env: None,
            trust_server_certificate: false,
            proposed_registry_id: None,
            temp: None,
        }
    }

    fn fixture(root: &Path, modern: bool) {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-evidence/extension-empty")
            .join(if modern {
                "native-8.5.1"
            } else {
                "native-8.3.27"
            });
        fs::create_dir_all(root.join("Languages")).unwrap();
        fs::copy(
            directory.join("Configuration.xml"),
            root.join("Configuration.xml"),
        )
        .unwrap();
        fs::copy(
            directory.join("Language.xml"),
            root.join("Languages/Русский.xml"),
        )
        .unwrap();
    }

    fn fresh_file(path: &Path, platform: &str) {
        use crate::{cli::InfobaseImportVerify, infobase_create::InfobaseCreateArgs};
        crate::infobase_create::create_infobase(&InfobaseCreateArgs {
            settings: None,
            native_config: None,
            platform: Some(crate::platform::parse(platform).unwrap()),
            source_version: None,
            db_path: Some(path.to_owned()),
            dbms: None,
            db_server: None,
            db_name: None,
            db_user: None,
            db_pwd: None,
            db_pwd_env: "IBCMD_DB_PSW".into(),
            sqlcmd: None,
            trust_server_certificate: false,
            locale: Some("ru_RU".into()),
            date_offset: 2000,
            create_database: true,
            import_dir: None,
            edt_source_profile: None,
            load_cf: None,
            verify: InfobaseImportVerify::Auto,
            script_output: None,
        })
        .unwrap();
    }

    #[test]
    fn first_sql_install_checks_name_and_purpose_from_the_admitted_graph() {
        let _export = crate::test_scratch::extension_export_lock();
        let scratch = TestScratch::new("sql-first-extension");
        let tree = scratch.join("source");
        let temp = scratch.join("temp");
        fs::create_dir(&temp).unwrap();
        fixture(&tree, false);
        let configuration = tree.join("Configuration.xml");
        let source = fs::read_to_string(&configuration).unwrap();
        fs::write(
            &configuration,
            source.replace("Version8_3_21", "Version8_3_27"),
        )
        .unwrap();
        let archive = compile_tree(&tree, None, Version::V2_20, &temp).unwrap();
        let identity = source_identity(&tree, &archive).unwrap();
        let id = Uuid::new_v4();
        let candidate = first_sql_candidate(&archive, &tree, &identity.name, id).unwrap();
        assert_eq!(candidate.version, identity.version);
        assert_eq!(candidate.purpose, 1);
        assert!(first_sql_candidate(&archive, &tree, "Another", id).is_err());
        assert!(
            first_sql_candidate(&archive, &tree, &identity.name, identity.configuration_id)
                .is_err()
        );
        let path = scratch.join("extension.cfe");
        super::super::extension_save::write_test_cfe(archive.rows, &path).unwrap();
        let mut source = SourceCfe::open(&path).unwrap();
        let decoded = source.decode_requested(Some(Version::V2_20)).unwrap();
        verify_cfe_source(&decoded, &tree, None, &temp).unwrap();
        let from_cfe = first_sql_candidate(&decoded, &tree, &identity.name, id).unwrap();
        assert_eq!(from_cfe.version, candidate.version);
        assert_eq!(from_cfe.purpose, candidate.purpose);
        drop(source);
        fs::write(&path, &fs::read(&path).unwrap()[..8]).unwrap();
        assert!(
            SourceCfe::open(&path)
                .and_then(|mut f| f.decode_requested(Some(Version::V2_20)))
                .is_err()
        );
        let modern = scratch.join("modern");
        fixture(&modern, true);
        let other = compile_tree(&modern, None, Version::V2_21, &temp).unwrap();
        assert!(first_sql_candidate(&other, &modern, &identity.name, id).is_err());
    }

    #[test]
    fn actual_first_install_preflight_binds_authored_sources_and_cfe_without_publication() {
        let _export = crate::test_scratch::extension_export_lock();
        let scratch = TestScratch::new("first-install-preflight");
        for (platform, version, modern) in [
            ("8.3.27.2214", Version::V2_20, false),
            ("8.5.1.1529", Version::V2_21, true),
        ] {
            let root = scratch.join(platform);
            fs::create_dir(&root).unwrap();
            let tree = root.join("source");
            let temp = root.join("temp");
            fs::create_dir(&temp).unwrap();
            fixture(&tree, modern);
            let mut check_args = args(&format!("platform-{platform}"));
            check_args.source_dir = Some(tree.clone());
            check_args.temp = Some(temp.clone());
            let result = check(&check_args).unwrap();
            assert!(
                result.strict_source_verified
                    && result.read_only
                    && !result.publication_supported
                    && !result.runtime_build_verified
            );
            assert_eq!(result.graph_rows, 3);
            let archive = compile_tree(&tree, None, version, &temp).unwrap();
            let cfe = root.join("owned.cfe");
            super::super::extension_save::write_test_cfe(archive.rows, &cfe).unwrap();
            check_args.cfe = Some(cfe.clone());
            let graph = check(&ExtensionFirstInstallCheckArgs {
                cfe: Some(cfe),
                ..args(&check_args.platform_profile)
            })
            .unwrap();
            assert!(
                !graph.strict_source_verified
                    && !graph.publication_supported
                    && graph.registry.is_none()
            );
            assert_eq!(graph.configuration_id, result.configuration_id);
            let db = root.join("db");
            fresh_file(&db, platform);
            let db_file = db.join("1Cv8.1CD");
            let before = fs::read(&db_file).unwrap();
            check_args.db_path = Some(db.clone());
            check_args.proposed_registry_id =
                Some("c0010000-0000-4000-8000-000000000001".parse().unwrap());
            let observation = check(&check_args).unwrap();
            assert!(observation.strict_source_verified && !observation.publication_supported);
            let registry = observation.registry.unwrap();
            assert!(
                registry.held_ordinary_inventory_verified
                    && registry.idle_generation_verified
                    && registry.proposed_registry_id_checked
            );
            assert_eq!(registry.rows, 0);
            assert_eq!(fs::read(&db_file).unwrap(), before);
            assert!(!ibcmd_filedb::backup_file(&db).exists());
            let path = tree.join("Configuration.xml");
            let original = fs::read_to_string(&path).unwrap();
            let changed =
                original.replace("<Version>1.0.1.1</Version>", "<Version>1.0.840.1</Version>");
            assert_ne!(changed, original);
            fs::write(&path, changed).unwrap();
            assert!(check(&check_args).is_err());
            assert_eq!(fs::read(&db_file).unwrap(), before);
            assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
        }
    }

    #[test]
    fn main_source_sink_compares_native_module_files_not_raw_storage_bytes() {
        let scratch = TestScratch::new("first-install-native-module-projection");
        let root = scratch.join("source");
        let path = Path::new("CommonModules/Example/Ext/Module.bsl");
        fs::create_dir_all(root.join(path.parent().unwrap())).unwrap();
        let raw = b"Procedure Example()\nEndProcedure\n";
        let native = crate::mssql_dump::native_module_file_bytes(raw);
        assert_ne!(native, raw);
        fs::write(root.join(path), &native).unwrap();
        let witness = seal_tree(&root, None, true).unwrap();
        let output = PathBuf::from("main-source-module-projection");
        let sink = MainSourceSink::new(output.clone(), &witness);
        sink.accept(&output.join(path), raw).unwrap();
        sink.finish().unwrap();

        // Do not normalize the supplied source: its canonical filesystem
        // bytes must match the native-format projection, not arbitrary text.
        fs::write(root.join(path), raw).unwrap();
        let witness = seal_tree(&root, None, true).unwrap();
        let sink = MainSourceSink::new(output.clone(), &witness);
        assert!(sink.accept(&output.join(path), raw).is_err());
    }

    #[test]
    fn actual_first_install_binds_main_reference_source_to_active_target() {
        use std::ffi::OsString;
        let _export = crate::test_scratch::extension_export_lock();
        let scratch = TestScratch::new("first-install-active-base");
        let main_fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
        for (platform, modern, main_fixture) in [
            ("8.3.27.2214", false, "empty-xml-8.3.27"),
            ("8.5.1.1529", true, "empty-xml-8.5.1"),
        ] {
            let root = scratch.join(platform);
            fs::create_dir(&root).unwrap();
            let tree = root.join("extension");
            fixture(&tree, modern);
            let db = root.join("db");
            fresh_file(&db, platform);
            let main_input = root.join("main-input");
            let main_fixture = main_fixtures.join(main_fixture);
            let witness = seal_tree(&main_fixture, None, true).unwrap();
            witness
                .copy_source_child(&main_fixture, Path::new(""), &main_input)
                .unwrap();
            // Include a real asset from the compact clean-room module fixture.
            let module = "CommonModules/ФайловаяБазаПроверка";
            let module_descriptor = format!("{module}.xml");
            let module_body = format!("{module}/Ext/Module.bsl");
            let tiny = main_fixtures.join("tiny-source");
            let descriptor = fs::read_to_string(tiny.join(&module_descriptor)).unwrap();
            let descriptor = if modern {
                descriptor
            } else {
                descriptor
                    .replace("version=\"2.21\"", "version=\"2.20\"")
                    .replace(
                        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                        "",
                    )
            };
            fs::create_dir_all(main_input.join(module).join("Ext")).unwrap();
            fs::write(main_input.join(&module_descriptor), descriptor).unwrap();
            let stored_example = fs::read(tiny.join(&module_body)).unwrap();
            let raw_module = std::str::from_utf8(
                stored_example
                    .strip_prefix(b"\xef\xbb\xbf")
                    .unwrap_or(&stored_example),
            )
            .unwrap()
            .replace("\r\n", "\n");
            fs::write(main_input.join(&module_body), raw_module.as_bytes()).unwrap();
            let configuration = main_input.join("Configuration.xml");
            let xml = fs::read_to_string(&configuration).unwrap();
            fs::write(
                &configuration,
                xml.replace(
                    "</ChildObjects>",
                    "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
                ),
            )
            .unwrap();
            let main = root.join("main");
            let temp = root.join("temp");
            fs::create_dir(&temp).unwrap();
            let db_arg = OsString::from(format!("--db-path={}", db.display()));
            let platform_arg = OsString::from(format!("--platform={platform}"));
            let run = |action: &str, tail: OsString| {
                assert_eq!(
                    crate::dropin::run_infobase(&[
                        "config".into(),
                        action.into(),
                        db_arg.clone(),
                        platform_arg.clone(),
                        tail,
                    ]),
                    0,
                    "{platform} {action}"
                );
            };
            run("import", main_input.into_os_string());
            run("apply", "--dynamic=disable".into());
            run("export", main.clone().into_os_string());
            assert_eq!(
                fs::read(main.join(&module_body)).unwrap(),
                crate::mssql_dump::native_module_file_bytes(raw_module.as_bytes())
            );
            let db_file = db.join("1Cv8.1CD");
            let backup = ibcmd_filedb::backup_file(&db);
            let before = fs::read(&db_file).unwrap();
            let previous_backup = fs::read(&backup).unwrap();
            let request = ExtensionFirstInstallCheckArgs {
                source_dir: Some(tree),
                base_source: Some(main.clone()),
                db_path: Some(db),
                temp: Some(temp.clone()),
                ..args(&format!("platform-{platform}"))
            };
            let report = check(&request).unwrap();
            assert!(!report.publication_supported);
            assert!(report.registry.unwrap().target_base_source_bound);
            let descriptor = main.join("Configuration.xml");
            let original = fs::read_to_string(&descriptor).unwrap();
            let old = "<Name>";
            let changed = original.replacen(old, "<Name>Unrelated", 1);
            assert_ne!(changed, original);
            fs::write(&descriptor, changed).unwrap();
            assert!(
                check(&request).is_err(),
                "a stale main source must be refused"
            );
            fs::write(&descriptor, original).unwrap();
            let body = main.join(module_body);
            let original_body = fs::read(&body).unwrap();
            let mut changed_body = original_body.clone();
            changed_body.extend_from_slice(b"\r\n// unrelated local edit\r\n");
            fs::write(&body, changed_body).unwrap();
            let error = check(&request).unwrap_err();
            assert!(format!("{error:#}").contains("active main source differs"));
            fs::write(&body, original_body).unwrap();
            let extra = main.join("extra.xml");
            fs::write(&extra, "unrelated").unwrap();
            assert!(
                check(&request).is_err(),
                "an unclassified main source file must be refused"
            );
            fs::remove_file(&extra).unwrap();
            assert!(
                check(&request)
                    .unwrap()
                    .registry
                    .unwrap()
                    .target_base_source_bound
            );
            assert_eq!(fs::read(&db_file).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), previous_backup);
            assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
        }
    }

    #[test]
    fn certificate_opt_in_requires_explicit_mssql_target() {
        let mut request = args("platform-8.3.27.2214");
        request.trust_server_certificate = true;
        assert!(
            check(&request)
                .unwrap_err()
                .to_string()
                .contains("explicit MSSQL target")
        );
        request.db_name = Some("disposable".into());
        request.dbms = Some("PostgreSQL".into());
        assert!(
            check(&request)
                .unwrap_err()
                .to_string()
                .contains("explicit MSSQL target")
        );
    }

    #[test]
    fn registry_preflight_distinguishes_configuration_and_physical_identities() {
        let identity = AuthoredIdentity {
            configuration_id: Uuid::from_u128(1),
            name: "NewExtension".into(),
            version: "1.0".into(),
        };
        let valid: Uuid = "c0010000-0000-4000-8000-000000000001".parse().unwrap();
        let existing = RegistryIdentity {
            id: valid,
            name: "Other".into(),
            configuration_id: Uuid::from_u128(2),
        };
        assert!(verify_registry(&[], &identity, Some(valid)).is_ok());
        assert!(verify_registry(&[], &identity, Some(identity.configuration_id)).is_err());
        assert!(verify_registry(&[], &identity, Some(Uuid::nil())).is_err());
        assert!(verify_registry(&[existing], &identity, Some(valid)).is_err());
        assert!(
            verify_registry(
                &[RegistryIdentity {
                    id: valid,
                    name: "newextension".into(),
                    configuration_id: Uuid::from_u128(2)
                }],
                &identity,
                None
            )
            .is_err()
        );
        assert!(
            verify_registry(
                &[RegistryIdentity {
                    id: valid,
                    name: "Other".into(),
                    configuration_id: identity.configuration_id
                }],
                &identity,
                None
            )
            .is_err()
        );
    }

    #[test]
    fn contextual_source_preflight_preserves_owned_module_and_bound_main_language() {
        let _export = crate::test_scratch::extension_export_lock();
        let scratch = TestScratch::new("first-install-context");
        let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let copy_tree = |old: &Path, new: &Path| {
            let witness = seal_tree(old, None, true).unwrap();
            witness.require_complete_source_paths().unwrap();
            witness.copy_source_child(old, Path::new(""), new).unwrap();
        };
        for (profile, dialect, extension, base, old_language) in [
            (
                "8.3.27.2214",
                Version::V2_20,
                "external/test_extension/expected",
                "file-infobase/empty-xml-8.3.27",
                "a6538854-b6da-4e1b-b3f1-15d24cfa84f2",
            ),
            (
                "8.5.1.1529",
                Version::V2_21,
                "external/v85_extension/test_extension",
                "file-infobase/empty-xml-8.5.1",
                "b462cb69-0b01-489d-b065-16344f4ee704",
            ),
        ] {
            let root = scratch.join(profile);
            fs::create_dir(&root).unwrap();
            let tree = root.join("source");
            let main = root.join("main");
            let temp = root.join("temp");
            fs::create_dir(&temp).unwrap();
            copy_tree(&fixture_root.join(extension), &tree);
            copy_tree(&fixture_root.join(base), &main);
            let file = main.join("Languages/Русский.xml");
            let original = fs::read_to_string(&file).unwrap();
            let changed = original.replace(old_language, "00000000-0000-0000-0000-000000000001");
            assert_ne!(changed, original);
            fs::write(&file, changed).unwrap();
            let file = tree.join("Configuration.xml");
            let original = fs::read_to_string(&file).unwrap();
            let changed = original.replace("<Version/>", "<Version>1.0.840</Version>");
            assert_ne!(changed, original);
            fs::write(&file, changed).unwrap();
            let mut request = ExtensionFirstInstallCheckArgs {
                source_dir: Some(tree.clone()),
                base_source: Some(main.clone()),
                temp: Some(temp.clone()),
                ..args(&format!("platform-{profile}"))
            };
            let report = check(&request).unwrap();
            assert!(
                report.strict_source_verified
                    && report.supplied_main_source_context
                    && !report.publication_supported
            );
            let package = compile_tree(&tree, Some(&main), dialect, &temp).unwrap();
            let cfe = root.join("contextual.cfe");
            super::super::extension_save::write_test_cfe(package.rows, &cfe).unwrap();
            request.cfe = Some(cfe);
            assert!(check(&request).unwrap().strict_source_verified);
            if dialect == Version::V2_21 {
                request.platform_profile = "platform-8.5.1.1150".to_owned();
                let report = check(&request).unwrap();
                assert!(report.strict_source_verified && !report.runtime_build_verified);
            }
            assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
        }
    }

    #[test]
    fn complete_graph_candidate_refuses_a_manifest_named_for_wrong_outer_identity() {
        let scratch = TestScratch::new("first-install-wrong-root");
        let rows_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-evidence/extension-empty/rows");
        let incorrect = "c0010000-0000-4000-8000-000000000001";
        let rows = vec![crate::mssql_extension_stage::ExtensionStageRow::new(
            incorrect,
            fs::read(rows_root.join("6a5f6dac-3040-4142-b853-482f745e1e4b.bin")).unwrap(),
        )];
        let manifest = crate::mssql_extension_stage::generate_source_configinfo_manifest(
            &crate::mssql_extension_stage::ConfigInfoIdentity {
                storage_format: 80_327,
                configuration_id: incorrect.parse().unwrap(),
                descriptor: Vec::new(),
                features: Vec::new(),
            },
            &rows,
            ibcmd_schema::extension_registry::SqlExtensionStorageLayout::source_content_name,
            &mut || Ok(()),
        )
        .unwrap();
        let mut rows = rows
            .into_iter()
            .map(|row| (row.logical_name, row.binary_data))
            .collect::<BTreeMap<_, _>>();
        rows.insert(
            "configinfo".into(),
            crate::module_blob::deflate_raw(&manifest).unwrap(),
        );
        let cfe = scratch.join("wrong.cfe");
        super::super::extension_save::write_test_cfe(rows, &cfe).unwrap();
        let err = check(&ExtensionFirstInstallCheckArgs {
            cfe: Some(cfe),
            ..args("platform-8.3.27.2214")
        })
        .unwrap_err();
        assert!(format!("{err:#}").contains("does not match the root descriptor UUID"));
    }
}
