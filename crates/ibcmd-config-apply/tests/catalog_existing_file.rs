//! Populated ordinary File catalog lifecycle; no platform or external database.
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use ibcmd_config_apply::portable::{ExistingStructuralBuild, PublicationPlan};
use ibcmd_config_apply::{file_apply, restructure::bootstrap::BootstrapProfile, snapshot::file};
use ibcmd_filedb::{Cell, ConfigRow, FieldKind, FileDb, Mutation, Timestamp, open_for_write};
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure::names::{DbNames, deflate};
use ibcmd_restructure::service_cache::rows::{NAMES_TABLES, XDTO};
use ibcmd_restructure_engine::restructure::{
    caches::{names_tables::NamesTables, xdto_types::reference_property},
    xdto::Model,
};
use uuid::Uuid;

#[path = "catalog_existing_file/flat_properties.rs"]
mod flat_properties;
#[path = "catalog_existing_file/hierarchical_property.rs"]
mod hierarchical_property;
#[path = "catalog_existing_file/incoming_reference.rs"]
mod incoming_reference;
#[path = "../../../tests/common/owner_members.rs"]
#[allow(dead_code)]
mod owner_members;
#[path = "../../../tests/common/selected_scalar_templates.rs"]
#[allow(dead_code)]
mod selected_scalar_templates;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> Scratch {
    let path = std::env::temp_dir().join(format!("ibcmd-existing-catalog-{}", Uuid::new_v4()));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/file-infobase/empty.1CD.gz")[..],
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    scratch
}

fn stage(path: &Path, profile: BootstrapProfile, extra: bool) {
    stage_with_other(path, profile, extra, false);
}

fn stage_with_other(path: &Path, profile: BootstrapProfile, extra: bool, other: bool) {
    stage_cohort(path, profile, extra, other, false);
}

fn stage_cohort(path: &Path, profile: BootstrapProfile, extra: bool, other: bool, templates: bool) {
    stage_catalog(path, profile, extra, other, templates, None);
}

fn stage_catalog(
    path: &Path,
    profile: BootstrapProfile,
    extra: bool,
    other: bool,
    templates: bool,
    reference: Option<&str>,
) {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let catalog = match profile {
        BootstrapProfile::Platform83 => {
            "1c-fixtures/coverage/8.3.27.2342/catalogs/native/Catalogs/CovTemplate.xml"
        }
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
        BootstrapProfile::Platform85 => {
            "1c-fixtures/coverage/8.5.1.1529/combined/native/Catalogs/CovTemplate.xml"
        }
    };
    let mut children =
        owner_members::attribute_xml(&Uuid::from_u128(0x817001).to_string(), "StableText", true);
    if extra {
        let mut attribute =
            owner_members::attribute_xml(&Uuid::from_u128(0x817002).to_string(), "ExtraText", true);
        if let Some(target) = reference {
            let start = attribute.find("<Type>").unwrap();
            let end = start + attribute[start..].find("</Type>").unwrap() + "</Type>".len();
            attribute.replace_range(
                start..end,
                &format!("<Type><v8:Type>cfg:CatalogRef.{target}</v8:Type></Type>"),
            );
            attribute = attribute.replace(
                r#"<FillValue xsi:type="xs:string"/>"#,
                r#"<FillValue xsi:nil="true"/>"#,
            );
        }
        children.push_str(&attribute);
    }
    let template = fs::read_to_string(fixtures.join(catalog)).unwrap();
    let catalog = owner_members::append_children(&template, &children);
    stage_catalog_xml(
        path,
        profile,
        catalog,
        other.then_some(template.as_str()),
        templates,
    );
}

fn stage_catalog_xml(
    path: &Path,
    profile: BootstrapProfile,
    catalog: String,
    other: Option<&str>,
    templates: bool,
) -> String {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let (base, version) = match profile {
        BootstrapProfile::Platform83 => ("empty-xml-8.3.27", "2.20"),
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
        BootstrapProfile::Platform85 => ("empty-xml-8.5.1", "2.21"),
    };
    let base = fixtures.join("file-infobase").join(base);
    let source = path.join("source");
    let mut config = fs::read_to_string(base.join("Configuration.xml"))
        .unwrap()
        .replace(
            "</ChildObjects>",
            if other.is_some() {
                "<Catalog>CovTemplate</Catalog><Catalog>OtherCatalog</Catalog></ChildObjects>"
            } else {
                "<Catalog>CovTemplate</Catalog></ChildObjects>"
            },
        );
    let mut files = vec![(
        source.join("Configuration.xml"),
        Arc::new(config.as_bytes().to_vec()),
    )];
    for entry in fs::read_dir(base.join("Languages")).unwrap() {
        let file = entry.unwrap().path();
        if file.extension().is_some_and(|ext| ext == "xml") {
            files.push((
                source.join("Languages").join(file.file_name().unwrap()),
                Arc::new(fs::read(file).unwrap()),
            ));
        }
    }
    files.push((
        source.join("Catalogs/CovTemplate.xml"),
        Arc::new(catalog.into_bytes()),
    ));
    if let Some(template) = other {
        let identities = template
            .split(|ch: char| !(ch.is_ascii_hexdigit() || ch == '-'))
            .filter(|part| part.len() == 36 && Uuid::parse_str(part).is_ok())
            .collect::<Vec<_>>();
        let mut second = template.replace("CovTemplate", "OtherCatalog");
        for (ordinal, identity) in identities.iter().enumerate() {
            second = second.replace(
                identity,
                &Uuid::from_u128(0x817100 + ordinal as u128).to_string(),
            );
        }
        files.push((
            source.join("Catalogs/OtherCatalog.xml"),
            Arc::new(second.into_bytes()),
        ));
    }
    if templates {
        let mut bytes = config.into_bytes();
        selected_scalar_templates::append(
            &fixtures.join("file-infobase"),
            &source,
            profile == BootstrapProfile::Platform85,
            &mut bytes,
            &mut files,
        );
        config = String::from_utf8(bytes).unwrap();
    }
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(config.as_bytes()).unwrap();
    let mut rows = BTreeMap::from([
        ("root".to_owned(), deflate(&root::root_row(&facts)).unwrap()),
        (
            "version".to_owned(),
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ]);
    for entry in context.index.objects.values() {
        let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
        rows.insert(
            entry.uuid.clone(),
            deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap()).unwrap(),
        );
    }
    if templates {
        use ibcmd_compiler_families::compiler::families::template_payload;
        for (ordinal, (_, _, extension, identity)) in
            selected_scalar_templates::TEMPLATES.iter().enumerate()
        {
            let bytes = selected_scalar_templates::INITIAL[ordinal];
            let body = if *extension == "txt" {
                template_payload::encode_text_source(bytes).unwrap()
            } else {
                template_payload::encode_binary_source(bytes).unwrap()
            };
            rows.insert(format!("{}.0", Uuid::from_u128(*identity)), body);
        }
    }
    let names = rows.keys().cloned().collect::<Vec<_>>();
    rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
    rows.insert("deleted".into(), deflate("\u{feff}0".as_bytes()).unwrap());
    let rows = rows
        .into_iter()
        .map(|(file_name, binary)| ConfigRow {
            file_name,
            part_no: 0,
            creation: Timestamp([0; 7]),
            modified: Timestamp([0; 7]),
            attributes: 0,
            data_size: binary.len() as u64,
            binary,
        })
        .collect::<Vec<_>>();
    open_for_write(path)
        .unwrap()
        .replace("CONFIGSAVE", &rows)
        .unwrap();
    context.index.objects["Catalog.CovTemplate"].uuid.clone()
}

fn exact_build(profile: BootstrapProfile) -> ExistingStructuralBuild {
    match profile {
        BootstrapProfile::Platform83 => ExistingStructuralBuild::Platform83_2214,
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
        BootstrapProfile::Platform85 => ExistingStructuralBuild::Platform85_1529,
    }
}

fn apply_exact(
    path: &Path,
    profile: BootstrapProfile,
) -> anyhow::Result<file_apply::FileApplyReport> {
    file_apply::apply_with_structural_build(path, Some(profile), None, Some(exact_build(profile)))
}

fn names(db: &mut FileDb) -> DbNames {
    DbNames::parse_row(
        &db.config_rows("PARAMS")
            .unwrap()
            .iter()
            .find(|r| r.file_name == "DBNames")
            .unwrap()
            .binary,
    )
    .unwrap()
}

const READER_PATH: &str = "IBCMD_TEST_EXISTING_CATALOG_READER";
const READER_READY: &str = "catalog reader ready";

#[test]
fn existing_catalog_adds_ordinary_string_preserving_population_and_repeat() {
    if let Some(path) = std::env::var_os(READER_PATH) {
        let _reader = FileDb::open(Path::new(&path)).unwrap();
        eprintln!("{READER_READY}");
        std::io::stdin().read_line(&mut String::new()).unwrap();
        return;
    }
    verify_catalog_addition(None, Attempt::RejectFirst(assert_reader_blocks_apply));
}

fn assert_reader_blocks_apply(path: &Path, profile: BootstrapProfile) {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    // POSIX record locks belong to a process, so the reader must be a separate one.
    let mut reader = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "existing_catalog_adds_ordinary_string_preserving_population_and_repeat",
            "--nocapture",
        ])
        .env(READER_PATH, path)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    let signal = BufReader::new(reader.stderr.as_mut().unwrap()).read_line(&mut ready);
    let attempt = (ready.trim() == READER_READY).then(|| apply_exact(path, profile));
    // Closing stdin releases the reader before retry or assertion failure.
    let output = reader.wait_with_output().unwrap();
    signal.unwrap();
    assert!(
        output.status.success(),
        "reader failed: {ready}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let error = attempt
        .expect("reader did not signal readiness")
        .unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<ibcmd_filedb::Error>(),
            Some(ibcmd_filedb::Error::Busy(_))
        ),
        "{profile:?}: {error:#}"
    );
}

#[test]
fn existing_catalog_cancellation_after_planning_preserves_stage_and_retries() {
    const CHILD: &str = "IBCMD_TEST_EXISTING_CATALOG_CANCEL";
    const DONE: &str = "catalog cancellation checked";

    // The cancellation flag is process-wide. Run the two profiles alone.
    if std::env::var_os(CHILD).is_some() {
        verify_catalog_addition(None, Attempt::RejectFirst(assert_cancelled_after_planning));
        verify_catalog_addition(None, Attempt::RejectFirst(assert_cancelled_at_publication));
        eprintln!("{DONE}");
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "existing_catalog_cancellation_after_planning_preserves_stage_and_retries",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stderr.lines().any(|line| line == DONE),
        "catalog cancellation child failed: {}{stderr}",
        String::from_utf8_lossy(&output.stdout)
    );
}

fn assert_cancelled_after_planning(path: &Path, profile: BootstrapProfile) {
    let session = open_for_write(path).unwrap();
    let flag = Arc::new(AtomicBool::new(true));
    let error = apply_catalog_plan(session, profile, Some(flag)).unwrap_err();
    assert!(ibcmd_cancel::is_cancelled(&error), "{profile:?}: {error:#}");
}

fn assert_cancelled_at_publication(path: &Path, profile: BootstrapProfile) {
    use std::sync::atomic::Ordering;

    let work = ibcmd_filedb::backup_file(path).with_extension("tmp");
    assert!(!work.try_exists().unwrap());
    let flag = Arc::new(AtomicBool::new(false));
    let signal = flag.clone();
    let session = ibcmd_filedb::open_for_write_source(path, move || {
        // The work file appears after the entry guard. Let the writer finish
        // and verify the new schema; the final guard observes cancellation.
        if !signal.load(Ordering::Relaxed) && work.try_exists()? {
            signal.store(true, Ordering::Relaxed);
        }
        Ok(())
    })
    .unwrap();
    let error = apply_catalog_plan(session, profile, Some(flag)).unwrap_err();
    let Some(ibcmd_filedb::Error::Refused(reason)) = error.downcast_ref() else {
        panic!("{profile:?}: expected a publication refusal, got {error:#}");
    };
    assert_eq!(reason, &ibcmd_cancel::Cancelled.to_string());
}

fn catalog_plan(
    session: &mut ibcmd_filedb::WriteSession,
    profile: BootstrapProfile,
) -> (file::FileSnapshot, PublicationPlan) {
    use ibcmd_config_apply::{portable::plan_change, snapshot::StoredTimestamp};

    let source = file::read(session).unwrap();
    let context = file_apply::read_change_context_with_build(
        session,
        &source,
        profile,
        Some(exact_build(profile)),
    )
    .unwrap();
    let plan = plan_change(
        &source.configuration,
        &context,
        &StoredTimestamp::File(Timestamp::now_local().unwrap().0),
    )
    .unwrap();
    assert!(plan.structural_plan().is_some());
    (source, plan)
}

fn apply_catalog_plan(
    mut session: ibcmd_filedb::WriteSession,
    profile: BootstrapProfile,
    flag: Option<Arc<AtomicBool>>,
) -> anyhow::Result<file_apply::FileApplyReport> {
    let (source, plan) = catalog_plan(&mut session, profile);
    let _scope = flag.map(ibcmd_cancel::scope);
    file_apply::apply_plan(session, &source, &plan)
}

const INTERRUPT_PROFILE: &str = "IBCMD_TEST_EXISTING_CATALOG_INTERRUPT";
const INTERRUPTED: i32 = 73;

#[test]
fn existing_catalog_interrupted_copy_preserves_stage_and_retries() {
    use std::sync::atomic::Ordering;

    if let Ok(profile) = std::env::var(INTERRUPT_PROFILE) {
        let profile = match profile.as_str() {
            "Platform83" => BootstrapProfile::Platform83,
            "Platform85" => BootstrapProfile::Platform85,
            _ => panic!("unexpected child profile {profile}"),
        };
        let path = std::env::current_dir().unwrap();
        let work = ibcmd_filedb::backup_file(&path).with_extension("tmp");
        let copying = AtomicBool::new(false);
        let session = ibcmd_filedb::open_for_write_source(&path, move || {
            // copy_checked checks before each read. Exit after the first
            // write, bypassing the writer's error handling and destructors.
            if work.try_exists()? && copying.swap(true, Ordering::Relaxed) {
                std::process::exit(INTERRUPTED);
            }
            Ok(())
        })
        .unwrap();
        apply_catalog_plan(session, profile, None).unwrap();
        panic!("copy was not interrupted");
    }
    verify_catalog_addition(None, Attempt::RejectFirst(assert_interrupted_copy));
}

fn assert_interrupted_copy(path: &Path, profile: BootstrapProfile) {
    // The parent owns the scratch directory and cleans it even if the child fails.
    let backup = ibcmd_filedb::backup_file(path);
    let work = backup.with_extension("tmp");
    assert!(!work.try_exists().unwrap());
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "existing_catalog_interrupted_copy_preserves_stage_and_retries",
            "--nocapture",
        ])
        .current_dir(path)
        .env(INTERRUPT_PROFILE, format!("{profile:?}"))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(INTERRUPTED),
        "{profile:?}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!backup.with_extension("bak.new").try_exists().unwrap());
    assert!(work.symlink_metadata().unwrap().is_file());
    let copied = fs::read(&work).unwrap();
    let original = fs::read(ibcmd_filedb::data_file(path)).unwrap();
    assert!(!copied.is_empty() && copied.len() < original.len());
    assert!(original.starts_with(&copied));

    let error = apply_exact(path, profile).unwrap_err();
    let Some(ibcmd_filedb::Error::Refused(reason)) = error.downcast_ref() else {
        panic!("{profile:?}: expected an interrupted write refusal, got {error:#}");
    };
    assert!(reason.contains(work.to_string_lossy().as_ref()), "{reason}");
    assert_eq!(fs::read(&work).unwrap(), copied);
    fs::remove_file(work).unwrap();
}

#[test]
fn existing_catalog_adds_direct_reference_preserving_population_and_repeat() {
    for target in ["CovTemplate", "OtherCatalog"] {
        verify_catalog_addition(Some(target), Attempt::Direct);
    }
}

#[cfg(windows)]
#[test]
fn existing_catalog_preserves_both_backups_when_backup_rename_fails() {
    verify_catalog_addition(None, Attempt::LockedBackup);
}

enum Attempt {
    Direct,
    RejectFirst(fn(&Path, BootstrapProfile)),
    #[cfg(windows)]
    LockedBackup,
}

#[cfg(windows)]
fn apply_with_locked_backup(path: &Path, profile: BootstrapProfile, backup: &Path) -> PathBuf {
    use std::os::windows::fs::OpenOptionsExt;

    // Deny replacement of the previous backup, leaving the database unlocked.
    // The first rename publishes the schema before the second one fails.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1 | 2) // FILE_SHARE_READ | FILE_SHARE_WRITE, without FILE_SHARE_DELETE
        .open(backup)
        .unwrap();
    let failure = apply_exact(path, profile).unwrap_err();
    drop(held);
    let Some(ibcmd_filedb::Error::Published { recovery, error }) =
        failure.downcast_ref::<ibcmd_filedb::Error>()
    else {
        panic!("{profile:?}: expected a committed database, got {failure:#}");
    };
    // Windows reports ERROR_ACCESS_DENIED or ERROR_SHARING_VIOLATION.
    assert!(matches!(error.raw_os_error(), Some(5 | 32)), "{error}");
    assert_eq!(recovery, &backup.with_extension("bak.new"));
    recovery.clone()
}

fn verify_catalog_addition(reference: Option<&str>, attempt: Attempt) {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let other = reference == Some("OtherCatalog");
        let scratch = fixture();
        stage_with_other(&scratch.0, profile, false, other);
        apply_exact(&scratch.0, profile).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let before_names = names(&mut db);
        let retained = before_names
            .number_of(&Uuid::from_u128(0x817001).to_string(), "Fld")
            .unwrap();
        let retained_column = format!("_FLD{retained}");
        let owner = before_names
            .entries
            .iter()
            .filter(|entry| entry.kind == "Reference")
            .find(|entry| {
                db.table(&format!("_Reference{}", entry.number))
                    .unwrap()
                    .fields
                    .iter()
                    .any(|field| field.name == retained_column)
            })
            .unwrap();
        let table = format!("_Reference{}", owner.number);
        let original_def = db.table(&table).unwrap().clone();
        assert!(!original_def.indexes.is_empty());
        drop(db);
        let records = (0..2)
            .map(|ordinal| {
                original_def
                    .fields
                    .iter()
                    .map(|f| match f.kind {
                        FieldKind::Binary => {
                            Cell::Binary(vec![
                                if f.name == "_IDRREF" { 4 + ordinal } else { 0 };
                                f.length as usize
                            ])
                        }
                        FieldKind::RowVersion => Cell::RowVersion([8 + ordinal; 16]),
                        FieldKind::Bool => Cell::Bool(false),
                        FieldKind::Numeric => Cell::Number("0".into()),
                        FieldKind::VarString | FieldKind::FixedString => {
                            Cell::String(match f.name.as_str() {
                                "_CODE" => format!("R0{ordinal}"),
                                "_DESCRIPTION" => format!("row-{ordinal}"),
                                _ => format!("kept α{ordinal}"),
                            })
                        }
                        FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
                        FieldKind::Image => Cell::Binary(Vec::new()),
                        FieldKind::Text => Cell::String(String::new()),
                    })
                    .collect()
            })
            .collect::<Vec<_>>();
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: &table,
                rows: &records,
            }])
            .unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let old = db.rows(&table).unwrap();
        db.verify_table_indexes(&table).unwrap();
        drop(db);
        stage_catalog(&scratch.0, profile, true, other, false, reference);
        let image = scratch.0.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        let before = fs::read(&image).unwrap();
        let prior_backup = fs::read(&backup).unwrap();
        let check_pending = |path: &Path| {
            let mut reopened = FileDb::open(path).unwrap();
            assert!(!reopened.config_rows("CONFIGSAVE").unwrap().is_empty());
            let pending = reopened.table(&table).unwrap();
            assert_eq!(pending.fields, original_def.fields);
            assert_eq!(pending.indexes, original_def.indexes);
            assert_eq!(reopened.rows(&table).unwrap(), old);
            reopened.verify_table_indexes(&table).unwrap();
        };
        if let Attempt::RejectFirst(reject) = attempt {
            reject(&scratch.0, profile);
            assert!(!backup.with_extension("tmp").try_exists().unwrap());
            assert!(!backup.with_extension("bak.new").try_exists().unwrap());
            assert_eq!(fs::read(&image).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), prior_backup);
            check_pending(&scratch.0);
        }
        let recovery = match attempt {
            Attempt::Direct | Attempt::RejectFirst(_) => {
                let result = apply_exact(&scratch.0, profile);
                if result.is_err() {
                    assert_eq!(fs::read(&image).unwrap(), before);
                    assert_eq!(fs::read(&backup).unwrap(), prior_backup);
                }
                let result = result.unwrap_or_else(|e| panic!("{profile:?}: {e:#}"));
                assert!(!result.nothing_to_apply);
                assert_eq!(result.restructured_tables, 1);
                backup.clone()
            }
            #[cfg(windows)]
            Attempt::LockedBackup => {
                assert_ne!(prior_backup, before);
                let recovery = apply_with_locked_backup(&scratch.0, profile, &backup);
                assert_eq!(fs::read(&backup).unwrap(), prior_backup);
                recovery
            }
        };
        assert_eq!(fs::read(&recovery).unwrap(), before);
        let mut db = FileDb::open(&scratch.0).unwrap();
        let after_names = names(&mut db);
        let added = after_names
            .number_of(&Uuid::from_u128(0x817002).to_string(), "Fld")
            .unwrap();
        let occupied = before_names
            .entries
            .iter()
            .map(|e| e.number)
            .collect::<std::collections::BTreeSet<_>>();
        let expected = match profile {
            BootstrapProfile::Platform83 => before_names.max + 1,
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
            BootstrapProfile::Platform85 => (owner.number..=before_names.max)
                .find(|n| !occupied.contains(n))
                .unwrap_or(before_names.max + 1),
        };
        assert_eq!(added, expected, "exact-profile ledger allocation");
        println!(
            "{profile:?}: previous max={}, added={added}, rows={}",
            before_names.max,
            old.len()
        );
        assert_eq!(
            after_names.number_of(&Uuid::from_u128(0x817001).to_string(), "Fld"),
            before_names.number_of(&Uuid::from_u128(0x817001).to_string(), "Fld")
        );
        let (added_field, default) = if reference.is_some() {
            (format!("_FLD{added}RREF"), Cell::Binary(vec![0; 16]))
        } else {
            (format!("_FLD{added}"), Cell::String(String::new()))
        };
        let def = db.table(&table).unwrap().clone();
        let actual = db.rows(&table).unwrap();
        assert_eq!(actual.len(), old.len());
        assert_eq!(def.fields.len(), original_def.fields.len() + 1);
        assert!(!def.indexes.is_empty());
        for (ordinal, (actual, old)) in actual.iter().zip(&old).enumerate() {
            for (field, cell) in def.fields.iter().zip(actual) {
                if field.name == added_field {
                    if reference.is_some() {
                        assert_eq!(field.kind, FieldKind::Binary);
                        assert_eq!(field.length, 16);
                    }
                    assert_eq!(cell, &default);
                } else if field.kind == FieldKind::RowVersion {
                    let mut expected = [0; 16];
                    for half in expected.chunks_exact_mut(8) {
                        half[..4].copy_from_slice(&1u32.to_le_bytes());
                        half[4..].copy_from_slice(&(ordinal as u32).to_le_bytes());
                    }
                    assert_eq!(cell, &Cell::RowVersion(expected));
                } else {
                    let slot = original_def
                        .fields
                        .iter()
                        .position(|f| f.name == field.name)
                        .unwrap();
                    assert_eq!(cell, &old[slot]);
                }
            }
        }
        db.verify_table_indexes(&table).unwrap();
        assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
        let reference_table = reference.map(|target| {
            let params = db.config_rows("PARAMS").unwrap();
            let cache = |name| {
                let row = params.iter().find(|row| row.file_name == name).unwrap();
                ibcmd_restructure::names::inflate(&row.binary).unwrap()
            };
            let names = NamesTables::parse(&cache(NAMES_TABLES)).unwrap();
            let binding = names
                .entries
                .iter()
                .find(|entry| entry.name == format!("Catalog.{target}"))
                .unwrap();
            let model = Model::open(&cache(XDTO)).unwrap();
            let field = reference_property("ExtraText", &format!("CatalogRef.{target}"), false);
            assert!(
                std::str::from_utf8(model.xml())
                    .unwrap()
                    .contains(field.trim())
            );
            binding.table.as_ref().unwrap().sql.clone()
        });
        drop(db);
        let mut session = open_for_write(&scratch.0).unwrap();
        let after = file::read(&mut session).unwrap();
        assert!(after.configuration.validate().unwrap().staged.is_none());
        if let Some(target) = reference_table {
            use ibcmd_restructure::schema::{DbSchema, TypeEntry};

            let schema = DbSchema::parse(&after.configuration.published_schema).unwrap();
            let view = schema.named(table.trim_start_matches('_')).unwrap();
            let fields = view.fields().unwrap();
            let field = fields
                .iter()
                .find(|field| field.name == format!("Fld{added}"))
                .unwrap();
            assert_eq!(field.types, [TypeEntry::new("R", 0, 0, &target, 3)]);
            assert!(!field.nullable);
        }
        drop(session);
        let published = fs::read(&image).unwrap();
        assert!(apply_exact(&scratch.0, profile).unwrap().nothing_to_apply);
        assert!(
            file_apply::apply(&scratch.0, Some(profile))
                .unwrap()
                .nothing_to_apply
        );
        let check_publication = || {
            assert_eq!(fs::read(&image).unwrap(), published);
            assert_eq!(fs::read(&recovery).unwrap(), before);
            if recovery != backup {
                assert_eq!(fs::read(&backup).unwrap(), prior_backup);
            }
        };
        check_publication();

        // Use the reported recovery path even when the previous .bak survived.
        let restored = scratch.0.join("restored");
        fs::create_dir(&restored).unwrap();
        fs::copy(&recovery, restored.join("1Cv8.1CD")).unwrap();
        check_pending(&restored);
        let mut session = open_for_write(&restored).unwrap();
        let (source, plan) = catalog_plan(&mut session, profile);
        if recovery != backup {
            // The older backup has the same active configuration but no pending
            // change. Read its own snapshot so the refusal checks the plan's
            // source, independent of the filesystem identity of either copy.
            let previous = scratch.0.join("previous");
            fs::create_dir(&previous).unwrap();
            let previous_image = previous.join("1Cv8.1CD");
            fs::copy(&backup, &previous_image).unwrap();
            let mut other = open_for_write(&previous).unwrap();
            assert_eq!(other.rows(&table).unwrap(), old);
            let stale = file::read(&mut other).unwrap();
            assert_eq!(stale.configuration.active, source.configuration.active);
            assert!(stale.configuration.staged.is_empty());
            let error = file_apply::apply_plan(other, &stale, &plan).unwrap_err();
            assert_eq!(
                error.to_string(),
                "configuration publication source changed"
            );
            assert_eq!(fs::read(&previous_image).unwrap(), prior_backup);
            assert_eq!(fs::read_dir(&previous).unwrap().count(), 1);
        }
        let replay = file_apply::apply_plan(session, &source, &plan).unwrap();
        assert_eq!(replay.restructured_tables, 1);
        let mut recovered = open_for_write(&restored).unwrap();
        let restored_def = recovered.table(&table).unwrap();
        assert_eq!(restored_def.fields, def.fields);
        assert_eq!(restored_def.indexes, def.indexes);
        assert_eq!(recovered.rows(&table).unwrap(), actual);
        recovered.verify_table_indexes(&table).unwrap();
        let replayed = file::read(&mut recovered).unwrap().configuration;
        assert!(replayed.staged.is_empty());
        assert_eq!(replayed.active, after.configuration.active);
        assert_eq!(
            replayed.fingerprint().unwrap(),
            plan.output().fingerprint().unwrap()
        );
        check_publication();
    }
}

#[test]
fn existing_catalog_refuses_duplicate_reference_target_binding() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage(&scratch.0, profile, false);
        apply_exact(&scratch.0, profile).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut params = db.config_rows("PARAMS").unwrap();
        drop(db);
        let row = params
            .iter_mut()
            .find(|row| row.file_name == NAMES_TABLES)
            .unwrap();
        let mut names =
            NamesTables::parse(&ibcmd_restructure::names::inflate(&row.binary).unwrap()).unwrap();
        let duplicate = names
            .entries
            .iter()
            .find(|entry| entry.name == "Catalog.CovTemplate")
            .unwrap()
            .clone();
        names.entries.push(duplicate);
        row.binary = deflate(&names.render()).unwrap();
        row.data_size = row.binary.len() as u64;
        open_for_write(&scratch.0)
            .unwrap()
            .replace("PARAMS", &params)
            .unwrap();
        stage_catalog(&scratch.0, profile, true, false, false, Some("CovTemplate"));
        assert_refusal(
            &scratch.0,
            profile,
            "does not uniquely bind its type in NamesTables",
        );
    }
}

fn assert_refusal(path: &Path, profile: BootstrapProfile, reason: &str) {
    let image = path.join("1Cv8.1CD");
    let backup = ibcmd_filedb::backup_file(path);
    let before = fs::read(&image).unwrap();
    let prior = fs::read(&backup).unwrap();
    let error = apply_exact(path, profile).unwrap_err();
    assert!(
        format!("{error:#}").contains(reason),
        "{profile:?}: {error:#}"
    );
    assert_eq!(fs::read(&image).unwrap(), before);
    assert_eq!(fs::read(&backup).unwrap(), prior);
}

fn catalog_with_retained_template(case: &str) {
    check_retained_template(case, false);
}

fn staged_sheet_cf(path: &Path, profile: BootstrapProfile) -> (Vec<ConfigRow>, String, String) {
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
    use ibcmd_restructure::{
        brace::{Brace, serialize_row},
        configuration_service::convert_cf_versions_for_database,
    };
    stage_cohort(path, profile, false, false, true);
    let mut rows = FileDb::open(path)
        .unwrap()
        .config_rows("CONFIGSAVE")
        .unwrap();
    let (name, _, _, id) = selected_scalar_templates::TEMPLATES[0];
    let owner = Uuid::from_u128(id).to_string();
    let body = format!("{owner}.0");
    let sheet_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><CommonTemplate uuid="{owner}"><Properties><Name>{name}</Name><Synonym/><Comment/><TemplateType>SpreadsheetDocument</TemplateType></Properties></CommonTemplate></MetaDataObject>"#
    );
    let sheet_descriptor = compile_descriptor(
        "CommonTemplate",
        Path::new(""),
        sheet_xml.as_bytes(),
        &DescriptorContext::standalone("2.20"),
    )
    .unwrap();
    let build = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
        BootstrapProfile::Platform85 => "8.5.1.1150",
    };
    let xml = fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{build}/corpus-mxl-font-merge-values/native/CommonTemplates/CovMxlFontValue00/Ext/Template.xml"
    ))).unwrap();
    let packed =
        ibcmd_compiler::compiler::bodies::mxl_native::pack_moxel_spreadsheet_blob_from_xml(&xml)
            .unwrap()
            .blob;

    let names = rows
        .iter()
        .map(|row| row.file_name.clone())
        .filter(|name| name != "deleted")
        .collect::<std::collections::BTreeSet<_>>();
    let is_content = |name: &&String| !matches!(name.as_str(), "root" | "version" | "versions");
    let mut entries: Vec<_> = names
        .iter()
        .filter(is_content)
        .filter(|&n| n != &owner && n != &body)
        .collect();
    let fresh = || Uuid::new_v4().to_string();
    let mut fields = vec![
        Brace::num(1),
        Brace::num(entries.len() as i64 + 1),
        Brace::str(""),
        Brace::atom(fresh()),
    ];
    entries.extend([&owner, &body]);
    for name in entries {
        fields.extend([Brace::str(name), Brace::atom(fresh())]);
    }
    let versions =
        convert_cf_versions_for_database(&serialize_row(&Brace::list(fields)), &names, &fresh())
            .unwrap();
    for (key, payload) in [
        (owner.as_str(), deflate(&sheet_descriptor).unwrap()),
        (body.as_str(), packed),
        ("versions", deflate(&versions).unwrap()),
    ] {
        let row = rows.iter_mut().find(|row| row.file_name == key).unwrap();
        row.data_size = payload.len() as u64;
        row.binary = payload;
    }
    (rows, owner, body)
}

#[test]
fn identical_reimport_preserves_verified_uncounted_cf_template_pair() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        let (staged, owner, body) = staged_sheet_cf(&scratch.0, profile);
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIGSAVE", &staged)
            .unwrap();
        apply_exact(&scratch.0, profile).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let active = db.config_rows("CONFIG").unwrap();
        let params = db.config_rows("PARAMS").unwrap();
        drop(db);
        let marker = staged
            .iter()
            .find(|row| row.file_name == "deleted")
            .unwrap();
        let before = active.iter().find(|r| r.file_name == "versions").unwrap();
        let version_bytes = inflate_complete_row(&before.binary).unwrap();
        let versions = parse_versions_plain(&version_bytes).unwrap();
        let original = String::from_utf8(version_bytes).unwrap();
        let nil = Uuid::nil().to_string();
        for name in ["root", "version", &owner, &body] {
            assert_eq!(versions.entries[name], nil);
        }
        let service_stamp = &versions.entries["versions"];
        for variant in [
            "copy",
            "payload",
            "one-stamp",
            "service",
            "extra",
            "reused",
            "generation",
            "order",
            "counted-prefix",
            "unrelated",
        ] {
            let mut current = active.clone();
            if variant == "payload" {
                let row = current.iter_mut().find(|r| r.file_name == body).unwrap();
                row.binary.push(0);
                row.data_size += 1;
            } else if !matches!(variant, "copy" | "generation") {
                let fresh = Uuid::new_v4().to_string();
                let other = Uuid::from_u128(selected_scalar_templates::TEMPLATES[1].3).to_string();
                let plain = match variant {
                    "one-stamp" => original.replace(
                        &format!("\"{owner}\",{nil}"),
                        &format!("\"{owner}\",{fresh}"),
                    ),
                    "service" => {
                        original.replace(&format!("\"root\",{nil}"), &format!("\"root\",{fresh}"))
                    }
                    "extra" => original.replace(&versions.entries[&other], &nil),
                    "counted-prefix" => {
                        let count = versions.entries.len() + 1;
                        original.replacen(
                            &format!("{{1,{count},"),
                            &format!("{{1,{},", count - 2),
                            1,
                        )
                    }
                    "unrelated" => original
                        .replace(
                            &format!("\"{owner}\",{nil}"),
                            &format!("\"{owner}\",{fresh}"),
                        )
                        .replace(&versions.entries[&other], &nil),
                    "order" => original.replace(
                        &format!("\"{owner}\",{nil},\"{body}\",{nil}"),
                        &format!("\"{body}\",{nil},\"{owner}\",{nil}"),
                    ),
                    "reused" => original.replace(service_stamp, &versions.generation),
                    _ => unreachable!(),
                };
                assert_ne!(plain, original);
                let row = current
                    .iter_mut()
                    .find(|r| r.file_name == "versions")
                    .unwrap();
                row.binary = deflate(plain.as_bytes()).unwrap();
                row.data_size = row.binary.len() as u64;
            }
            let mut pending = current.clone();
            if variant == "generation" {
                let row = pending
                    .iter_mut()
                    .find(|r| r.file_name == "versions")
                    .unwrap();
                let changed = original.replace(&versions.generation, &Uuid::new_v4().to_string());
                row.binary = deflate(changed.as_bytes()).unwrap();
                row.data_size = row.binary.len() as u64;
            }
            pending.push(marker.clone());
            open_for_write(&scratch.0)
                .unwrap()
                .mutate(&[
                    Mutation::Config {
                        table: "CONFIG",
                        rows: &current,
                    },
                    Mutation::Config {
                        table: "CONFIGSAVE",
                        rows: &pending,
                    },
                ])
                .unwrap();
            if variant != "copy" {
                assert_refusal(
                    &scratch.0,
                    profile,
                    if variant == "payload" {
                        "invalid retained CommonTemplate body"
                    } else {
                        "retained descriptor is not a scalar template"
                    },
                );
                continue;
            }
            let applied = apply_exact(&scratch.0, profile).unwrap();
            assert!(!applied.nothing_to_apply);
            let mut db = FileDb::open(&scratch.0).unwrap();
            assert_eq!(db.config_rows("CONFIG").unwrap(), active);
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            assert_eq!(db.config_rows("PARAMS").unwrap(), params);
            drop(db);
            assert!(apply_exact(&scratch.0, profile).unwrap().nothing_to_apply);
        }
    }
}

#[test]
fn identical_reimport_checks_retained_template_bodies_and_stamps() {
    for case in ["invalid", "unknown-suffix", "nil-version"] {
        check_retained_template(case, true);
    }
}

fn check_retained_template(case: &str, reimport: bool) {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage_cohort(&scratch.0, profile, false, false, true);
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        stage_cohort(&scratch.0, profile, true, false, true);
        let owner = Uuid::from_u128(selected_scalar_templates::TEMPLATES[0].3).to_string();
        let body = format!("{owner}.0");
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut active = db.config_rows("CONFIG").unwrap();
        let mut pending = db.config_rows("CONFIGSAVE").unwrap();
        drop(db);
        let retained = active
            .iter()
            .find(|r| r.file_name == body)
            .unwrap()
            .binary
            .clone();
        assert_eq!(
            pending.iter().find(|r| r.file_name == body).unwrap().binary,
            retained
        );
        let reason = match case {
            "valid" => None,
            "invalid" => {
                for row in active
                    .iter_mut()
                    .chain(&mut pending)
                    .filter(|r| r.file_name == body)
                {
                    row.binary.push(0);
                    row.data_size = row.binary.len() as u64;
                }
                Some("invalid retained CommonTemplate body")
            }
            "unknown-suffix" => {
                let mut extra = active.iter().find(|r| r.file_name == body).unwrap().clone();
                extra.file_name = format!("{owner}.99");
                for rows in [&mut active, &mut pending] {
                    rows.push(extra.clone());
                    let version = rows.iter_mut().find(|r| r.file_name == "versions").unwrap();
                    version.binary =
                        ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
                            &version.binary,
                            std::slice::from_ref(&extra.file_name),
                            true,
                        )
                        .unwrap()
                        .blob;
                    version.data_size = version.binary.len() as u64;
                }
                Some("CommonTemplate body")
            }
            "nil-version" => {
                use ibcmd_restructure::configuration_service::{
                    inflate_complete_row, parse_native_database_versions_plain,
                };
                for rows in [&mut active, &mut pending] {
                    let version = rows.iter_mut().find(|r| r.file_name == "versions").unwrap();
                    let plain = inflate_complete_row(&version.binary).unwrap();
                    let map = parse_native_database_versions_plain(&plain).unwrap();
                    let stamp = &map.entries[&body];
                    let plain = String::from_utf8(plain)
                        .unwrap()
                        .replace(stamp, &Uuid::nil().to_string());
                    version.binary = deflate(plain.as_bytes()).unwrap();
                    version.data_size = version.binary.len() as u64;
                }
                Some("scalar template owner/body version is nil")
            }
            "changed" => {
                let row = pending.iter_mut().find(|r| r.file_name == body).unwrap();
                row.binary = ibcmd_compiler_families::compiler::families::template_payload::encode_text_source(selected_scalar_templates::CHANGED[0]).unwrap();
                row.data_size = row.binary.len() as u64;
                Some("existing Catalog additive stage changes unrelated row")
            }
            _ => panic!("unknown test case"),
        };
        if let Some(reason) = reason {
            if reimport {
                pending.clone_from(&active);
                let mut marker = pending
                    .iter()
                    .find(|r| r.file_name == "root")
                    .unwrap()
                    .clone();
                marker.file_name = "deleted".into();
                marker.binary = ibcmd_module_blob::deleted_row(&[]).unwrap();
                marker.data_size = marker.binary.len() as u64;
                pending.push(marker);
            }
            open_for_write(&scratch.0)
                .unwrap()
                .mutate(&[
                    Mutation::Config {
                        table: "CONFIG",
                        rows: &active,
                    },
                    Mutation::Config {
                        table: "CONFIGSAVE",
                        rows: &pending,
                    },
                ])
                .unwrap();
            assert_refusal(&scratch.0, profile, reason);
        } else {
            let image = scratch.0.join("1Cv8.1CD");
            let before = fs::read(&image).unwrap();
            let applied = apply_exact(&scratch.0, profile).unwrap();
            assert_eq!(applied.restructured_tables, 1);
            let mut db = FileDb::open(&scratch.0).unwrap();
            assert_eq!(
                db.config_rows("CONFIG")
                    .unwrap()
                    .iter()
                    .find(|r| r.file_name == body)
                    .unwrap()
                    .binary,
                retained
            );
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                before
            );
        }
    }
}

#[test]
fn existing_catalog_keeps_valid_unchanged_template() {
    catalog_with_retained_template("valid");
}

#[test]
fn existing_catalog_refuses_identical_malformed_template() {
    catalog_with_retained_template("invalid");
}

#[test]
fn existing_catalog_refuses_identical_unknown_template_suffix() {
    catalog_with_retained_template("unknown-suffix");
}

#[test]
fn existing_catalog_refuses_identical_template_nil_version() {
    catalog_with_retained_template("nil-version");
}

#[test]
fn existing_catalog_refuses_changed_template_even_when_typed() {
    catalog_with_retained_template("changed");
}

#[test]
fn existing_catalog_refuses_removal_and_wrong_physical_preimage() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage(&scratch.0, profile, true);
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        stage(&scratch.0, profile, false);
        let expected = match profile {
            BootstrapProfile::Platform83 => {
                "existing File route requires one additive Catalog attribute"
            }
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
            BootstrapProfile::Platform85 => {
                "1529 reusable-name allocation requires an observed existing plain Catalog own variable-string attribute addition"
            }
        };
        assert_refusal(&scratch.0, profile, expected);

        let scratch = fixture();
        stage(&scratch.0, profile, false);
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let ids = names(&mut db);
        let table = format!(
            "_Reference{}",
            ids.entries
                .iter()
                .find(|e| e.kind == "Reference")
                .unwrap()
                .number
        );
        let field = format!(
            "_FLD{}",
            ids.number_of(&Uuid::from_u128(0x817001).to_string(), "Fld")
                .unwrap()
        );
        let existing = db.table(&table).unwrap();
        let mut wrong = ibcmd_filedb::TableDefinition {
            name: existing.name.clone(),
            fields: existing.fields.clone(),
            indexes: existing.indexes.clone(),
        };
        wrong
            .fields
            .iter_mut()
            .find(|f| f.name == field)
            .unwrap()
            .length += 1;
        drop(db);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &wrong,
                rows: &[],
            }])
            .unwrap();
        stage(&scratch.0, profile, true);
        assert_refusal(&scratch.0, profile, "differs from old DBSchema");
    }
}

#[test]
fn exact_1529_allocation_refuses_already_occupied_physical_slot() {
    let profile = BootstrapProfile::Platform85;
    let scratch = fixture();
    stage(&scratch.0, profile, false);
    apply_exact(&scratch.0, profile).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let ledger = names(&mut db);
    let catalog = ledger
        .entries
        .iter()
        .find(|e| e.kind == "Reference")
        .unwrap();
    let occupied = ledger
        .entries
        .iter()
        .map(|e| e.number)
        .collect::<std::collections::BTreeSet<_>>();
    let next = (catalog.number..=ledger.max)
        .find(|number| !occupied.contains(number))
        .unwrap_or(ledger.max + 1);
    let physical = format!("_Reference{}", catalog.number);
    let table = db.table(&physical).unwrap();
    let mut wrong = ibcmd_filedb::TableDefinition {
        name: table.name.clone(),
        fields: table.fields.clone(),
        indexes: table.indexes.clone(),
    };
    wrong.fields.push(ibcmd_filedb::Field {
        name: format!("_FLD{next}"),
        kind: FieldKind::VarString,
        nullable: false,
        length: 12,
        precision: 0,
        case_insensitive: false,
    });
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &wrong,
            rows: &[],
        }])
        .unwrap();
    stage(&scratch.0, profile, true);
    assert_refusal(
        &scratch.0,
        profile,
        "unclassified File application column inventory",
    );
}

#[test]
fn exact_1529_refuses_unclassified_application_relation() {
    let profile = BootstrapProfile::Platform85;
    let scratch = fixture();
    stage(&scratch.0, profile, false);
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let ledger = names(&mut db);
    let catalog = ledger
        .entries
        .iter()
        .find(|e| e.kind == "Reference")
        .unwrap();
    let occupied = ledger
        .entries
        .iter()
        .map(|e| e.number)
        .collect::<std::collections::BTreeSet<_>>();
    let next = (catalog.number..=ledger.max)
        .find(|n| !occupied.contains(n))
        .unwrap();
    let table = db.table(&format!("_Reference{}", catalog.number)).unwrap();
    let orphan = ibcmd_filedb::TableDefinition {
        name: format!("_REFERENCE{next}"),
        fields: table.fields.clone(),
        indexes: table.indexes.clone(),
    };
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &orphan,
            rows: &[],
        }])
        .unwrap();
    stage(&scratch.0, profile, true);
    assert_refusal(&scratch.0, profile, "unclassified File relation inventory");
}

#[test]
fn existing_catalog_refuses_unclassified_other_application_column() {
    let profile = BootstrapProfile::Platform83;
    let scratch = fixture();
    stage_with_other(&scratch.0, profile, false, true);
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let ledger = names(&mut db);
    let other = ledger
        .number_of(&Uuid::from_u128(0x817100).to_string(), "Reference")
        .unwrap();
    let table = db.table(&format!("_Reference{other}")).unwrap();
    let mut unexpected = ibcmd_filedb::TableDefinition {
        name: table.name.clone(),
        fields: table.fields.clone(),
        indexes: table.indexes.clone(),
    };
    unexpected.fields.push(ibcmd_filedb::Field {
        name: format!("_LINENO{}", ledger.max + 1),
        kind: FieldKind::Numeric,
        nullable: false,
        length: 5,
        precision: 0,
        case_insensitive: false,
    });
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &unexpected,
            rows: &[],
        }])
        .unwrap();
    stage_with_other(&scratch.0, profile, true, true);
    assert_refusal(
        &scratch.0,
        profile,
        "unclassified File application column inventory",
    );
}

#[test]
fn ambiguous_catalog_build_refuses_additive_transition() {
    for profile in [BootstrapProfile::Platform85, BootstrapProfile::Platform83] {
        let scratch = fixture();
        stage(&scratch.0, profile, false);
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        stage(&scratch.0, profile, true);
        let image = scratch.0.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        let before = fs::read(&image).unwrap();
        let prior = fs::read(&backup).unwrap();
        let mismatched = match profile {
            BootstrapProfile::Platform83 => ExistingStructuralBuild::Platform85_1529,
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
            BootstrapProfile::Platform85 => ExistingStructuralBuild::Platform83_2214,
        };
        for (build, reason) in [
            (None, "requires an explicit exact supported build"),
            (
                Some(mismatched),
                "exact structural build does not match target profile",
            ),
        ] {
            let error =
                file_apply::apply_with_structural_build(&scratch.0, Some(profile), None, build)
                    .unwrap_err();
            assert!(format!("{error:#}").contains(reason));
            assert_eq!(fs::read(&image).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), prior);
        }
        assert!(file_apply::apply_with_expected_stage(&scratch.0, Some(profile), None).is_err());
        assert_eq!(fs::read(&image).unwrap(), before);
        assert_eq!(fs::read(&backup).unwrap(), prior);
    }
}

fn corrupt_ledger(change: impl Fn(&mut DbNames), reason: &str) {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage(&scratch.0, profile, false);
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut ledger = names(&mut db);
        let mut params = db.config_rows("PARAMS").unwrap();
        change(&mut ledger);
        let row = params
            .iter_mut()
            .find(|r| r.file_name == "DBNames")
            .unwrap();
        row.binary = ledger.to_row().unwrap();
        row.data_size = row.binary.len() as u64;
        drop(db);
        open_for_write(&scratch.0)
            .unwrap()
            .replace("PARAMS", &params)
            .unwrap();
        stage(&scratch.0, profile, true);
        assert_refusal(&scratch.0, profile, reason);
    }
}

#[test]
fn existing_catalog_refuses_duplicate_ledger_number() {
    corrupt_ledger(
        |ledger| {
            ledger.entries.push(ibcmd_restructure::names::NameEntry {
                uuid: Uuid::from_u128(0x817003).to_string(),
                kind: "Fld".into(),
                number: ledger.max,
            })
        },
        "conflicting DBNames allocation ledger",
    );
}

#[test]
fn existing_catalog_refuses_entry_above_ledger_header() {
    corrupt_ledger(
        |ledger| {
            ledger.entries.push(ibcmd_restructure::names::NameEntry {
                uuid: Uuid::from_u128(0x817003).to_string(),
                kind: "Fld".into(),
                number: ledger.max + 1,
            })
        },
        "conflicting DBNames allocation ledger",
    );
}

#[test]
fn existing_catalog_refuses_duplicate_ledger_owner() {
    corrupt_ledger(
        |ledger| {
            let mut field = ledger
                .entries
                .iter()
                .find(|e| e.kind == "Fld")
                .unwrap()
                .clone();
            field.kind = field.kind.to_ascii_uppercase();
            ledger.max += 1;
            field.number = ledger.max;
            ledger.entries.push(field);
        },
        "conflicting DBNames allocation ledger",
    );
}

#[test]
fn existing_catalog_refuses_wrong_declared_ledger_role() {
    corrupt_ledger(
        |ledger| {
            ledger
                .entries
                .iter_mut()
                .find(|e| e.kind == "Reference")
                .unwrap()
                .kind = "Document".into();
        },
        "DBSchema relation has no matching DBNames identity",
    );
}

fn field_role_as_declared_relation(role: &str) {
    use ibcmd_restructure::schema::{DbSchema, enumeration_entry, physical_tables};
    let profile = BootstrapProfile::Platform83;
    let scratch = fixture();
    stage(&scratch.0, profile, false);
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    let mut ledger = names(&mut db);
    ledger.max += 1;
    let number = ledger.max;
    ledger.entries.push(ibcmd_restructure::names::NameEntry {
        uuid: Uuid::from_u128(0x817004).to_string(),
        kind: role.into(),
        number,
    });
    let mut params = db.config_rows("PARAMS").unwrap();
    let row = params
        .iter_mut()
        .find(|r| r.file_name == "DBNames")
        .unwrap();
    row.binary = ledger.to_row().unwrap();
    row.data_size = row.binary.len() as u64;
    // A synthetic ordinary table declaration with internally matching
    // columns/number but a non-table allocation role is inconsistent.
    let mut published = db.rows("DBSCHEMA").unwrap();
    let Cell::Binary(old) = &published[0][0] else {
        panic!("unexpected schema row")
    };
    let mut entries = DbSchema::parse_strict(old).unwrap().tables().to_vec();
    let example = DbSchema::from_tables(vec![enumeration_entry(number)]);
    let invalid = String::from_utf8(example.to_text())
        .unwrap()
        .replace(&format!("Enum{number}"), &format!("{role}{number}"));
    let invalid = DbSchema::parse_strict(invalid.as_bytes()).unwrap();
    let projected = physical_tables(&invalid.view(0).unwrap()).unwrap();
    let definition = ibcmd_filedb::TableDefinition {
        name: projected[0].name.to_ascii_uppercase(),
        fields: projected[0]
            .columns
            .iter()
            .map(|c| {
                let (kind, length) = match c.sql_type {
                    ibcmd_restructure::schema::SqlType::Reference => (FieldKind::Binary, 16),
                    ibcmd_restructure::schema::SqlType::Numeric(10, 0) => (FieldKind::Numeric, 10),
                    _ => panic!("unexpected synthetic column {:?}", c.sql_type),
                };
                ibcmd_filedb::Field {
                    name: c.name.to_ascii_uppercase(),
                    kind,
                    length,
                    nullable: false,
                    precision: 0,
                    case_insensitive: false,
                }
            })
            .collect(),
        indexes: vec![],
    };
    entries.extend(invalid.tables().iter().cloned());
    let new = DbSchema::from_tables(entries).to_text();
    published[0][0] = Cell::Binary(new.clone());
    let mut storage = db.rows("SCHEMASTORAGE").unwrap();
    let current = db
        .table("SCHEMASTORAGE")
        .unwrap()
        .fields
        .iter()
        .position(|f| f.name == "CURRENTSCHEMA")
        .unwrap();
    storage[0][current] = Cell::Binary(new);
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "PARAMS",
                rows: &params,
            },
            Mutation::Rows {
                table: "DBSCHEMA",
                rows: &published,
            },
            Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &storage,
            },
            Mutation::Define {
                definition: &definition,
                rows: &[],
            },
        ])
        .unwrap();
    stage(&scratch.0, profile, true);
    assert_refusal(
        &scratch.0,
        profile,
        "DBSchema relation uses a field allocation role",
    );
}

#[test]
fn existing_catalog_refuses_attribute_role_as_declared_relation() {
    field_role_as_declared_relation("Fld");
}

#[test]
fn existing_catalog_refuses_line_number_role_as_declared_relation() {
    field_role_as_declared_relation("LineNo");
}

#[test]
fn existing_catalog_plan_binds_complete_service_postimage_and_physical_source() {
    use ibcmd_config_apply::{portable::plan_change, snapshot::StoredTimestamp};
    use ibcmd_restructure::service_cache::{CACHE_ORDER, DB_NAMES, DB_NAMES_VERSION, SI_VERSIONS};
    let profile = BootstrapProfile::Platform83;
    let scratch = fixture();
    stage(&scratch.0, profile, false);
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    stage(&scratch.0, profile, true);
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = file::read(&mut session).unwrap();
    let context = file_apply::read_change_context_with_build(
        &mut session,
        &source,
        profile,
        Some(exact_build(profile)),
    )
    .unwrap();
    let plan = plan_change(
        &source.configuration,
        &context,
        &StoredTimestamp::File(Timestamp::now_local().unwrap().0),
    )
    .unwrap();
    let before = source.configuration.fingerprint().unwrap();
    assert_ne!(before, plan.output().fingerprint().unwrap());
    let structural = plan.structural_plan().unwrap();
    assert_eq!(structural.caches.len(), CACHE_ORDER.len() + 1);
    let changed = |name: &str| {
        [DB_NAMES, DB_NAMES_VERSION, SI_VERSIONS]
            .iter()
            .chain(CACHE_ORDER.iter())
            .any(|service| name.eq_ignore_ascii_case(service))
    };
    let untouched = |rows: &[ibcmd_config_apply::snapshot::StoredRow]| {
        rows.iter()
            .filter(|row| !changed(&row.name))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(
        untouched(&source.configuration.params),
        untouched(&plan.output().params)
    );
    let expected = plan.output().fingerprint().unwrap();
    // A populated application record changes the held physical image while
    // leaving the complete configuration snapshot byte-identical.
    drop(session);
    let mut db = FileDb::open(&scratch.0).unwrap();
    let ledger = names(&mut db);
    let catalog = ledger
        .entries
        .iter()
        .find(|entry| entry.kind == "Reference")
        .unwrap();
    let table = format!("_Reference{}", catalog.number);
    let record = db
        .table(&table)
        .unwrap()
        .fields
        .iter()
        .map(|field| match field.kind {
            FieldKind::Binary => Cell::Binary(vec![
                if field.name == "_IDRREF" { 5 } else { 0 };
                field.length as usize
            ]),
            FieldKind::RowVersion => Cell::RowVersion([9; 16]),
            FieldKind::Bool => Cell::Bool(false),
            FieldKind::Numeric => Cell::Number("0".into()),
            FieldKind::VarString | FieldKind::FixedString => Cell::String("a".into()),
            FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
            FieldKind::Image => Cell::Binary(Vec::new()),
            FieldKind::Text => Cell::String(String::new()),
        })
        .collect::<Vec<_>>();
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: &table,
            rows: &[record],
        }])
        .unwrap();
    let image = scratch.0.join("1Cv8.1CD");
    let backup = ibcmd_filedb::backup_file(&scratch.0);
    let current = fs::read(&image).unwrap();
    let prior = fs::read(&backup).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    assert_eq!(
        file::read(&mut session)
            .unwrap()
            .configuration
            .fingerprint()
            .unwrap(),
        before
    );
    assert!(file_apply::apply_plan(session, &source, &plan).is_err());
    assert_eq!(fs::read(&image).unwrap(), current);
    assert_eq!(fs::read(&backup).unwrap(), prior);
    // A new held plan on the real stage can publish its exact postimage.
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = file::read(&mut session).unwrap();
    let context = file_apply::read_change_context_with_build(
        &mut session,
        &source,
        profile,
        Some(exact_build(profile)),
    )
    .unwrap();
    let plan = plan_change(
        &source.configuration,
        &context,
        &StoredTimestamp::File(Timestamp::now_local().unwrap().0),
    )
    .unwrap();
    let expected_new = plan.output().fingerprint().unwrap();
    assert_ne!(expected_new, expected);
    file_apply::apply_plan(session, &source, &plan).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let after = file::read(&mut session).unwrap();
    assert_eq!(after.configuration.fingerprint().unwrap(), expected_new);
}
