//! First registration on a settled 2214 infobase. No registry entry exists
//! during preparation. Apply reopens the entire namespaced stage and derives
//! the registration and DDL again from its admitted graph.
use super::*;
use crate::{
    cli::{MssqlActivateStagedExtensionArgs, MssqlLoadExtensionArgs},
    dropin::{
        extension_first_install::{FirstSqlCandidate, compile_tree, first_sql_candidate},
        extension_output::SourceTree,
        extension_update::sql::RegistryRow,
    },
    mssql_dump::{FileSink, config_check, config_save::MssqlGenerationCounts},
    mssql_extension_activation::{ExtensionActivationDryRun, ExtensionActivationMode},
    mssql_extension_load::{
        MssqlExtensionActivationReport, MssqlExtensionLoadEntry, MssqlExtensionLoadReport,
    },
    mssql_extensions::update::first_sql_envelope,
    mssql_platform_profile::{
        MssqlNativeProfileVerification, exclusive_session_gate,
        own_ras_processes_for_verified_exclusive,
    },
};
use ibcmd_core::{
    artifact::StorageProfileId,
    storage::{
        CompressionKind, MultipartIdentity, OpaqueStorageMetadata, StorageEntry, StorageImage,
        StorageKey, StorageName, StorageOrigin, StoragePayloads, StorageProvenance,
    },
};
use std::sync::Arc;
use uuid::Uuid;

use crate::mssql_extension_restructure::first::{Plan, prepare, require_supported_assets};

fn render(image: &StorageImage, source: &Path, base: BaseIndexProvider) -> Result<()> {
    fs::create_dir(source)?;
    let report = crate::mssql_dump::extension::export_extension_image_to_source(
        image,
        source,
        Version::V2_20,
        Some(base),
    )?;
    ensure!(
        report.storage.failed == 0 && report.storage.opaque == 0,
        "first SQL extension requires a complete schema projection"
    );
    Ok(())
}

struct MainTree(PathBuf);
impl FileSink for MainTree {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let relative = path.strip_prefix(&self.0)?;
        ensure!(
            relative
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
            "unexpected main source path"
        );
        fs::create_dir_all(path.parent().context("missing main file parent")?)?;
        use std::io::Write;
        let mut file = fs::File::create_new(path)?;
        if relative.extension().is_some_and(|ext| ext == "bsl") {
            file.write_all(&crate::mssql_dump::native_module_file_bytes(bytes))?;
        } else {
            file.write_all(bytes)?;
        }
        Ok(())
    }
}

fn connection(sql: &SqlExec, database: &str) -> Result<(Common, ConnectionConfig)> {
    let target = sql.target();
    let common = Common {
        dbms: Some("MSSQLServer".into()),
        db_server: Some(target.server.clone()),
        db_name: Some(database.into()),
        db_user: sql.user().map(str::to_owned),
        db_pwd: sql.password().map(str::to_owned),
        platform: Some(crate::platform::parse("8.3.27.2214")?),
        trust_server_certificate: target.trust_server_certificate,
        ..Default::default()
    };
    let config = resolve(&common)?;
    ensure!(
        config.db_name == database && config.db_server == target.server,
        "resolved SQL target changed"
    );
    Ok((common, config))
}

fn main_tree(
    sql: &SqlExec,
    config: &ConnectionConfig,
    counts: &BTreeMap<&'static str, u64>,
    main: &Path,
) -> Result<()> {
    let active = config_check::capture_settled_mssql(
        sql,
        &config.db_name,
        MssqlGenerationCounts {
            config: counts["Config"],
            configsave: counts["ConfigSave"],
        },
    )?;
    let args = crate::infobase::dump_args(
        config,
        None,
        None,
        config.trust_server_certificate,
        "IBCMD_DB_PSW",
        main.to_owned(),
        Vec::new(),
        Version::V2_20,
    );
    active.verify_main_source(args, Version::V2_20, Arc::new(MainTree(main.to_owned())))
}

fn content_image(archive: &Archive) -> Result<StorageImage> {
    let origin = StorageOrigin::new(
        StorageProfileId::parse("mssql-extension-8.3.27")?,
        StorageProvenance::new("verified first extension")?,
    );
    let mut entries = Vec::new();
    for entry in archive.manifest.entries() {
        crate::cancel::check()?;
        let key = &entry.logical_name;
        let packed = &archive.rows[key];
        entries.push(StorageEntry::new(
            StorageName::new(key)?,
            StorageKey::new(key)?,
            MultipartIdentity::single(),
            OpaqueStorageMetadata::empty(),
            StoragePayloads::new(copy(packed)?, crate::module_blob::inflate_raw(packed)?)?,
            CompressionKind::raw_deflate(),
            origin.clone(),
        )?);
    }
    Ok(StorageImage::new(entries)?)
}

struct Installation {
    id: [u8; 16],
    candidate: FirstSqlCandidate,
    root: [u8; 20],
    schema: Plan,
}

fn validate(
    sql: &SqlExec,
    config: &ConnectionConfig,
    counts: &BTreeMap<&'static str, u64>,
    scratch: &Path,
    archive: &Archive,
    name: &str,
    id: Uuid,
) -> Result<Installation> {
    let base =
        crate::mssql_dump::extension::mssql_active_extension_base_provider(sql, counts["Config"])?;
    let source = scratch.join("extension");
    let image = content_image(archive)?;
    render(&image, &source, base)?;
    let candidate = first_sql_candidate(archive, &source, name, id)?;
    let id = ibcmd_restructure::initial::reference_storage_bytes(id.as_bytes());
    let schema = prepare(
        sql,
        &config.db_name,
        &scratch.join("main"),
        &source,
        &image,
        id,
    )?;
    ensure!(
        !schema.sql.trim().is_empty(),
        "missing first SQL installation plan"
    );
    Ok(Installation {
        id,
        candidate,
        root: sha1::Sha1::digest(&archive.rows["configinfo"]).into(),
        schema,
    })
}

fn require_empty(counts: &BTreeMap<&'static str, u64>) -> Result<()> {
    ensure!(
        counts["Config"] > 0 && counts["_ExtensionsInfo"] == 0 && counts["ConfigCAS"] == 0,
        "first SQL installation requires an applied main configuration and empty extension storage"
    );
    Ok(())
}

pub(in crate::dropin::extension_bundle_import::mssql) fn plan_stage(
    sql: &SqlExec,
    config: &ConnectionConfig,
    counts: &BTreeMap<&'static str, u64>,
    name: &str,
    source: Option<&SourceTree>,
    archive: Option<&Archive>,
    temporary: Option<&Path>,
) -> Result<StagePlan> {
    require_empty(counts)?;
    with_private_payload(temporary, |scratch| {
        let main = scratch.join("main");
        main_tree(sql, config, counts, &main)?;
        let archive = match (source, archive) {
            (Some(tree), None) => {
                let path = scratch.join("input");
                tree.copy(&path)?;
                require_supported_assets(&path)?;
                compile_tree(&path, Some(&main), Version::V2_20, scratch)?
            }
            (None, Some(archive)) => Archive::admit(copy_rows(&archive.rows)?)?,
            _ => anyhow::bail!("expected one complete XML or CFE extension"),
        };
        let installation = validate(sql, config, counts, scratch, &archive, name, Uuid::new_v4())?;
        let mut plan = StagePlan::default();
        plan.stage_archive(name.to_owned(), installation.id, archive)?;
        Ok(plan)
    })
}

pub(crate) fn stage_xml_first(
    args: &MssqlLoadExtensionArgs,
    sql: &SqlExec,
    verified: MssqlNativeProfileVerification,
) -> Result<MssqlExtensionLoadReport> {
    let name = args
        .extension
        .as_deref()
        .context("missing extension name")?;
    validate_name(name)?;
    let client = sql
        .client()
        .context("first extension requires built-in SQL Server client")?;
    let (common, config) = connection(sql, &args.database)?;
    let tree = SourceTree::open_ordinary(&args.input_dir)?;
    ensure!(
        !std::env::temp_dir()
            .canonicalize()?
            .starts_with(tree.root.canonicalize()?),
        "scratch inside source"
    );
    let captured = with_mssql_extension_stage_reader(&common, &config, |sql, counts| {
        let held = sql.client().context("missing held SQL reader")?;
        let mut session = ClientReadSession(held);
        mssql_layout(&mut session)?;
        mssql_settled(&mut session, counts)?;
        let mut read = ClientReader(held);
        layout(&mut read)?;
        let plan = plan_stage(sql, &config, counts, name, Some(&tree), None, None)?;
        Ok(Capture {
            ids: catalog(&mut read, &args.database)?,
            counts: counts.clone(),
            hash: retained(&mut read, counts)?,
            offset: year_offset(&mut read)?,
            plan,
        })
    })?;
    let entry = first_stage_entry(name, &args.input_dir, &captured.plan)?;
    publish_capture(client, &args.database, &captured, &mut || tree.verify())?;
    Ok(MssqlExtensionLoadReport {
        schema_version: 1,
        database: args.database.clone(),
        claimed_platform_profile: verified.claimed_platform_profile,
        verified_platform_profile: verified.verified_platform_profile,
        storage_schema_sha256: verified.storage_schema_sha256,
        identity_source: verified.identity_source,
        physical_database_binding_verified: verified.physical_database_binding_verified,
        all_extensions: false,
        activation_required: true,
        dry_run: false,
        executed: true,
        extensions: vec![entry],
        unchanged_extensions: vec![],
        unchanged_warnings: BTreeMap::new(),
    })
}

fn first_stage_entry(
    name: &str,
    input_dir: &Path,
    plan: &StagePlan,
) -> Result<MssqlExtensionLoadEntry> {
    let rows = &plan.rows;
    let manifest = rows
        .iter()
        .find(|(k, _)| k.ends_with("__configinfo"))
        .context("missing staged manifest")?
        .1;
    Ok(MssqlExtensionLoadEntry {
        name: name.to_owned(),
        input_dir: input_dir.display().to_string(),
        staged_rows: rows.len(),
        staged_bytes: rows.values().map(|r| r.len() as u64).sum(),
        proposed_cas_root: format!("{:x}", sha1::Sha1::digest(manifest)),
        compiled_targets: rows.len() - 1,
        retained_base_targets: 0,
        selection: "tree",
        changed_files: vec![],
        compiled_objects: vec![],
        warnings: plan.warnings.clone(),
    })
}

struct Publication {
    install: Installation,
    ids: Vec<i64>,
    counts: BTreeMap<&'static str, u64>,
    protected: [u8; 32],
    offset: i32,
    staged: Storage,
    cas: BTreeMap<String, Vec<u8>>,
}

fn read_stage(rows: &Storage) -> Result<(Uuid, Archive)> {
    let first = rows
        .values()
        .next()
        .context("no first SQL extension stage")?;
    let (prefix, _) = first
        .name
        .split_once("__")
        .context("missing extension namespace")?;
    let namespace = Uuid::parse_str(prefix)?;
    ensure!(
        namespace.to_string() == prefix,
        "noncanonical first extension namespace"
    );
    let mut content = Vec::new();
    for row in rows.values() {
        let (owner, key) = row
            .name
            .split_once("__")
            .context("missing staged namespace")?;
        ensure!(
            owner == prefix
                && row.attributes == 0
                && row.part == 0
                && row.total == row.bytes.len() as u64,
            "first SQL installation requires one complete single-part namespace"
        );
        content.push((key.to_owned(), copy(&row.bytes)?));
    }
    Ok((namespace, Archive::admit(content)?))
}

fn cas_rows(archive: Archive) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut cas = BTreeMap::new();
    for bytes in archive.rows.into_values() {
        crate::cancel::check()?;
        let hash = format!("{:x}", sha1::Sha1::digest(&bytes));
        if let Some(known) = cas.get(&hash) {
            ensure!(known == &bytes, "ambiguous initial CAS payload");
        } else {
            cas.insert(hash, bytes);
        }
    }
    Ok(cas)
}

fn capture_publication(
    sql: &SqlExec,
    config: &ConnectionConfig,
    counts: &BTreeMap<&'static str, u64>,
    name: &str,
) -> Result<Publication> {
    require_empty(counts)?;
    let client = sql
        .client()
        .context("missing first extension SQL snapshot")?;
    let mut session = ClientReadSession(client);
    mssql_layout(&mut session)?;
    registry_layout(&mut session)?;
    mssql_settled_for_activation(&mut session, counts)?;
    let mut read = ClientReader(client);
    layout(&mut read)?;
    layout_for(&mut read, true)?;
    let staged = physical(&mut read, false, &BTreeSet::new(), counts["ConfigCASSave"])?;
    let (id, archive) = read_stage(&staged)?;
    let install = with_private_payload(None, |scratch| {
        main_tree(sql, config, counts, &scratch.join("main"))?;
        validate(sql, config, counts, scratch, &archive, name, id)
    })?;
    Ok(Publication {
        install,
        ids: catalog(&mut read, &config.db_name)?,
        counts: counts.clone(),
        protected: retained(&mut read, counts)?,
        offset: year_offset(&mut read)?,
        staged,
        cas: cas_rows(archive)?,
    })
}

/// The new row supplies the actual SQL timestamp embedded in its first
/// published envelope. No uncommitted placeholder is visible to readers.
fn register(
    read: &mut impl ReadRows,
    install: &Installation,
    name: &str,
    clock: &str,
) -> Result<RegistryRow> {
    let id = install.id;
    let purpose = install.candidate.purpose;
    let master = RegistryLayout::EMPTY_FILE_MASTER_NODE;
    let receipt=read.single(
        "INSERT dbo._ExtensionsInfo (_IDRRef,_ExtName,_ExtensionOrder,_ExtensionUsePurpose,_ExtensionScope,_MasterNode,_UsedInDistributedInfoBase,_UpdateTime,_ExtensionZippedInfo)
         OUTPUT CONVERT(varbinary(8),inserted._Version)
         VALUES (@P1,@P2,1,@P3,1,@P4,0x00,CONVERT(datetime2(0),@P5,126),0x)",
         &[SqlParam::Binary(&id),SqlParam::Text(name),SqlParam::I64(purpose),SqlParam::Text(master),SqlParam::Text(clock)],1)?;
    let prior = receipt
        .binary(0)?
        .try_into()
        .context("missing initial registry rowversion")?;
    let blob = first_sql_envelope(&install.candidate.version, install.root, prior)?;
    let receipt=read.single(
        "UPDATE dbo._ExtensionsInfo SET _ExtensionZippedInfo=@P3 OUTPUT CONVERT(varbinary(8),inserted._Version)
         WHERE _IDRRef=@P1 AND _Version=@P2 AND DATALENGTH(_ExtensionZippedInfo)=0",
        &[SqlParam::Binary(&id),SqlParam::Binary(&prior),SqlParam::Binary(&blob)],1)?;
    let next = receipt
        .binary(0)?
        .try_into()
        .context("missing published registry rowversion")?;
    require_registry_epoch(&blob, next)?;
    Ok(RegistryRow {
        id,
        name: name.into(),
        order: 1,
        purpose,
        scope: 1,
        master: master.into(),
        distributed: false,
        blob,
        update_time: clock.to_owned(),
        epoch: Epoch::Ms(next),
    })
}

fn publish(
    session: &mut dyn SqlSession,
    database: &str,
    name: &str,
    capture: &Publication,
    gate: &str,
) -> Result<()> {
    ensure!(
        session.query_rows(gate, &[])?.is_empty(),
        "unexpected session gate result"
    );
    let counts = protect_mssql_extension_activation(session, database)?;
    ensure!(
        counts == capture.counts,
        "first SQL extension census changed"
    );
    mssql_layout(session)?;
    registry_layout(session)?;
    mssql_settled_for_activation(session, &counts)?;
    let mut read = SessionReader(session);
    let (ids, locked) = lock(&mut read, database)?;
    ensure!(
        ids == capture.ids
            && locked == counts
            && year_offset(&mut read)? == capture.offset
            && retained(&mut read, &counts)? == capture.protected
            && physical(&mut read, false, &BTreeSet::new(), counts["ConfigCASSave"])?
                == capture.staged,
        "first SQL extension physical preimage changed"
    );
    layout(&mut read)?;
    layout_for(&mut read, true)?;
    crate::cancel::check()?;
    let clock=read.single("SELECT CONVERT(nvarchar(19),CONVERT(datetime2(0),DATEADD(year,@P1,SYSUTCDATETIME())),126)",&[SqlParam::I32(capture.offset)],1)?.text(0)?.to_owned();
    crate::dropin::extension_bundle_import::sql::validate_clock(&clock, b'T')?;
    let row = register(&mut read, &capture.install, name, &clock)?;
    let mut expected = Storage::new();
    for (hash, body) in &capture.cas {
        crate::cancel::check()?;
        let content = PhysicalRow::immutable(hash, &clock, body)?;
        insert_cas(&mut read, &content)?;
        expected.insert((hash.clone(), 0), content);
    }
    ensure!(
        session
            .query_rows(&capture.install.schema.sql, &[])?
            .is_empty(),
        "unexpected SQL extension schema receipt"
    );
    let mut read = SessionReader(session);
    for key in capture.staged.keys() {
        crate::cancel::check()?;
        let receipt=read.single("DELETE dbo.ConfigCASSave OUTPUT CONVERT(varbinary(256),deleted.FileName) WHERE CONVERT(varbinary(256),FileName)=@P1 AND PartNo=0",
            &[SqlParam::Binary(&encoded_name(&key.0))],1)?;
        exact_filename(&receipt, &key.0)?;
    }
    ensure!(
        physical(&mut read, true, &BTreeSet::new(), expected.len() as u64)? == expected
            && physical(&mut read, false, &BTreeSet::new(), 0)?.is_empty()
            && catalog(&mut read, database)? == capture.ids
            && read_registry(session, 1)? == BTreeMap::from([(row.id, row)]),
        "first SQL extension publication differs from plan"
    );
    ensure!(
        session.query_rows(gate, &[])?.is_empty(),
        "unexpected final session gate result"
    );
    crate::cancel::check()?;
    Ok(())
}

pub(crate) fn apply_first(
    args: &MssqlActivateStagedExtensionArgs,
    sql: &SqlExec,
    verified: MssqlNativeProfileVerification,
) -> Result<MssqlExtensionActivationReport> {
    ensure!(
        args.script_output.is_none() && args.recovery_output.is_none(),
        "first SQL installation requires held publication without script output"
    );
    validate_name(&args.extension)?;
    let client = sql
        .client()
        .context("first SQL installation requires the built-in SQL Server client")?;
    let (common, config) = connection(sql, &args.database)?;
    let captured = with_mssql_extension_stage_reader(&common, &config, |held, counts| {
        capture_publication(held, &config, counts, &args.extension)
    })?;
    let own = own_ras_processes_for_verified_exclusive(&args.rac, &args.ras_endpoint, &verified)?;
    let gate = exclusive_session_gate(
        57239,
        "first extension publication requires exclusive access",
        &own,
    );
    let quoted = ibcmd_config_apply::mssql_config_apply::model::quote_ident(&args.database)?;
    let work = format!(
        "USE {quoted}; SET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0; SET TRANSACTION ISOLATION LEVEL SERIALIZABLE; BEGIN TRANSACTION;"
    );
    client.run_script_with_precommit_guarded(
        &work,
        ScriptVariables::Refuse,
        &mut || crate::cancel::check().map_err(Into::into),
        &mut |session| publish(session, &args.database, &args.extension, &captured, &gate),
    )?;
    Ok(MssqlExtensionActivationReport {
        database: args.database.clone(),
        claimed_platform_profile: verified.claimed_platform_profile,
        verified_platform_profile: verified.verified_platform_profile,
        storage_schema_sha256: verified.storage_schema_sha256,
        identity_source: verified.identity_source,
        physical_database_binding_verified: verified.physical_database_binding_verified,
        extension: args.extension.clone(),
        dry_run: false,
        executed: true,
        activation: ExtensionActivationDryRun {
            mode: ExtensionActivationMode::Exclusive,
            namespace_prefix: extension_namespace_prefix(captured.install.id),
            prior_root_sha1: String::new(),
            published_root_sha1: cas_digest(captured.install.root)?.to_hex(),
            staged_rows: captured.staged.len(),
            staged_bytes: captured.staged.values().map(|r| r.total).sum(),
            immutable_cas_rows: captured.cas.len(),
            touched_tables: captured.install.schema.tables,
            no_op: false,
            live_cache_invalidation_verified: false,
            existing_sessions_retain_generation: false,
            recovery_token: String::new(),
            restructured_objects: captured.install.schema.objects,
        },
        script: None,
        recovery: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sql_stage_requires_one_namespace_and_an_intact_graph() -> Result<()> {
        let mut rows = Storage::new();
        let plan = crate::dropin::extension_bundle_import::tests::synthetic_plan(Version::V2_20);
        for (name, bytes) in plan.rows {
            rows.insert(
                (name.clone(), 0),
                PhysicalRow::immutable(&name, "4026-01-01T00:00:00", &bytes)?,
            );
        }
        assert!(read_stage(&rows).is_err());
        let prefix = extension_namespace_prefix([1; 16]);
        rows.retain(|key, _| key.0.starts_with(&prefix));
        let (id, archive) = read_stage(&rows)?;
        assert_eq!(id.to_string(), prefix);
        assert_eq!(cas_rows(archive)?.len(), 3);
        rows.pop_first();
        assert!(read_stage(&rows).is_err());
        Ok(())
    }

    #[test]
    fn first_sql_stage_reports_handler_warning_once() -> Result<()> {
        let _guard = crate::test_scratch::extension_export_lock();
        let scratch = crate::test_scratch::TestScratch::new("first-sql-handler");
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/external/adopted/form_events/input.cfe");
        let tree = scratch.join("source");
        crate::load::export_base(&base, &tree, Version::V2_20)?;
        let relative = "Catalogs/Справочник/Forms/ФормаЭлемента/Ext/Form.xml";
        let form = tree.join(relative);
        let original = fs::read_to_string(&form)?;
        let edited = original.replacen(
            "<Events>",
            r#"<Events><Event name="OnOpen" callType="Before">Discarded</Event>"#,
            1,
        );
        assert_ne!(edited, original);
        fs::write(form, edited)?;
        let temp = scratch.join("temp");
        fs::create_dir(&temp)?;
        let archive = compile_tree(&tree, None, Version::V2_20, &temp)?;
        assert_eq!(archive.warnings.len(), 1);
        let warning = archive.warnings[0].clone();
        assert!(warning.contains(relative) && warning.contains("Discarded"));
        let mut plan = StagePlan::default();
        plan.stage_archive("Sample".into(), [1; 16], archive)?;
        let entry = first_stage_entry("Sample", &tree, &plan)?;
        assert_eq!(entry.warnings, [warning.as_str()]);
        let mut output = Vec::new();
        crate::dropin::extension::write_extension_warnings(
            &mut output,
            &[entry],
            &BTreeMap::from([("Other".into(), vec!["retained".into()])]),
        )?;
        assert_eq!(
            String::from_utf8(output)?,
            format!("[WARN] Sample: {warning}\n[WARN] Other: retained\n")
        );
        Ok(())
    }

    struct Timestamps {
        epochs: std::vec::IntoIter<[u8; 8]>,
    }
    impl ReadRows for Timestamps {
        fn read(
            &mut self,
            sql: &str,
            params: &[SqlParam<'_>],
            each: &mut dyn FnMut(SqlRow) -> Result<()>,
        ) -> Result<()> {
            assert!(sql.contains("OUTPUT CONVERT(varbinary(8),inserted._Version)"));
            assert!(matches!(sql.split(' ').next(), Some("INSERT" | "UPDATE")));
            assert!(matches!(&params[0],SqlParam::Binary(id) if *id==[1;16]));
            each(SqlRow {
                result_set: 0,
                values: vec![SqlValue::Binary(self.epochs.next().unwrap().to_vec())],
            })
        }
    }

    #[test]
    fn first_sql_publication_uses_actual_registry_timestamps() -> Result<()> {
        let install = Installation {
            id: [1; 16],
            root: [2; 20],
            candidate: FirstSqlCandidate {
                purpose: 2,
                version: "1.0.0.1".into(),
            },
            schema: Plan {
                sql: String::new(),
                tables: vec![],
                objects: vec![],
            },
        };
        let run = |a: u64, b: u64| {
            register(
                &mut Timestamps {
                    epochs: vec![a.to_be_bytes(), b.to_be_bytes()].into_iter(),
                },
                &install,
                "Sample",
                "4026-01-01T00:00:00",
            )
        };
        let row = run(2004, 2024)?;
        assert_eq!(row.epoch.stamp()?, 2024u64.to_be_bytes());
        assert_eq!(
            row.blob,
            first_sql_envelope("1.0.0.1", [2; 20], 2004u64.to_be_bytes())?
        );
        assert!(run(0, 1).is_err());
        assert!(run(2024, 2024).is_err());
        assert!(run(2024, 2004).is_err());
        Ok(())
    }

    #[test]
    fn first_sql_combined_xml_and_cfe_share_the_first_registration_profile() -> Result<()> {
        let _guard = crate::test_scratch::extension_export_lock();
        let corpus = std::env::var_os("IBCMD_RS_EXTENSION_TEST_CORPUS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("tests/fixtures/1c-fixtures"));
        let root = corpus.join("coverage/8.3.27.2214/extensions/combined-real-world");
        let tree = root.join("native/CovCombined");
        let main = root.join("input/base");
        let scratch = crate::test_scratch::TestScratch::new("first-sql-xml-cfe");
        let temp = scratch.join("temp");
        fs::create_dir(&temp)?;
        let path = scratch.join("first.cfe");
        fs::write(
            &path,
            crate::module_blob::decode_base64_mime(&fs::read_to_string(
                root.join("variants/CovCombined.cfe.b64"),
            )?)
            .context("invalid fixture")?,
        )?;
        let from_cfe = SourceCfe::open(&path)?.decode()?;
        let from_xml = compile_tree(&tree, Some(&main), Version::V2_20, &temp)?;
        for archive in [from_cfe, from_xml] {
            let id = Uuid::new_v4();
            let context = crate::extension::base_context::read(&main, Version::V2_20)?;
            let rendered = scratch.join(id.to_string());
            render(
                &content_image(&archive)?,
                &rendered,
                Arc::new(move || Some(context.clone())),
            )?;
            let candidate = first_sql_candidate(&archive, &rendered, "CovCombined", id)?;
            assert_eq!(candidate.purpose, 2);
            assert_eq!(candidate.version, "1.2.0.7");
            assert_eq!(
                content_image(&archive)?.entries().len() + 1,
                archive.rows.len()
            );
            let count = archive.rows.len();
            let mut plan = StagePlan::default();
            plan.stage_archive(
                "CovCombined".into(),
                ibcmd_restructure::initial::reference_storage_bytes(id.as_bytes()),
                archive,
            )?;
            let staged = plan
                .rows
                .into_iter()
                .map(|(name, bytes)| {
                    Ok((
                        (name.clone(), 0),
                        PhysicalRow::immutable(&name, "4026-01-01T00:00:00", &bytes)?,
                    ))
                })
                .collect::<Result<Storage>>()?;
            let (actual, graph) = read_stage(&staged)?;
            assert_eq!(actual, id);
            let cas = cas_rows(graph)?;
            assert!(cas.len() < count);
            for (hash, bytes) in cas {
                assert_eq!(hash, format!("{:x}", sha1::Sha1::digest(bytes)));
            }
        }
        Ok(())
    }
}
