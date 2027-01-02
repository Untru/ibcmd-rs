//! `infobase config export|import --db-path` (#373–#375) on file infobases
//! written by 1C:Enterprise 8.5.1.1150 (`tests/fixtures/file-infobase`). No
//! platform runs here: the export is compared with the platform's export of
//! the same file, and an import is read back through the export.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "support/accumulation_register_source.rs"]
mod accumulation_register_source;
#[path = "support/common_attribute_source.rs"]
mod common_attribute_source;
#[path = "support/defined_type_source.rs"]
mod defined_type_source;
#[path = "support/file_enum_value_removal.rs"]
mod file_enum_value_removal;
#[path = "support/file_storage_854.rs"]
mod file_storage_854;
#[path = "support/information_register_source.rs"]
mod information_register_source;
#[path = "support/retained_eds_selected_file.rs"]
mod retained_eds_selected_file;
#[path = "support/retained_report_main_schema.rs"]
mod retained_report_main_schema;
#[path = "support/selected_postgres.rs"]
mod selected_postgres;
#[path = "common/selected_scalar_templates.rs"]
mod selected_scalar_templates;
#[path = "support/static_registry_source.rs"]
mod static_registry_source;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase")
}

/// A fresh scratch directory for one test, removed on drop.
struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ibcmd-file-infobase-{}-{sequence}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

/// Unpacks `<name>.1CD.gz` into `<dir>/<name>/1Cv8.1CD`; returns the infobase
/// directory.
fn infobase(dir: &Path, name: &str) -> PathBuf {
    let mut packed = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixtures().join(format!("{name}.1CD.gz"))).unwrap(),
    )
    .read_to_end(&mut packed)
    .unwrap();
    let db = dir.join(name);
    fs::create_dir_all(&db).unwrap();
    fs::write(db.join("1Cv8.1CD"), packed).unwrap();
    db
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .output()
        .expect("run ibcmd-rs")
}

fn ok(output: &Output) {
    assert!(
        output.status.success(),
        "exit {:?}\nstdout: {}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn db_path(db: &Path) -> std::ffi::OsString {
    let mut arg = std::ffi::OsString::from("--db-path=");
    arg.push(db);
    arg
}

fn export(db: &Path, out: &Path) -> Output {
    run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(db),
        out.as_os_str(),
    ])
}

fn import(db: &Path, tree: &Path) -> Output {
    run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "import".as_ref(),
        &db_path(db),
        tree.as_os_str(),
    ])
}

fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            let relative = entry
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (relative, fs::read(entry.path()).unwrap())
        })
        .collect()
}

/// The trees hold the same files, byte for byte, but for `ignored`.
fn assert_same_tree(expected: &Path, actual: &Path, ignored: &[&str]) {
    let keep = |map: BTreeMap<String, Vec<u8>>| {
        map.into_iter()
            .filter(|(path, _)| !ignored.contains(&path.as_str()))
            .collect::<BTreeMap<_, _>>()
    };
    let (expected, actual) = (keep(files(expected)), keep(files(actual)));
    let missing: Vec<_> = expected
        .keys()
        .filter(|k| !actual.contains_key(*k))
        .collect();
    let extra: Vec<_> = actual
        .keys()
        .filter(|k| !expected.contains_key(*k))
        .collect();
    let differ: Vec<_> = expected
        .iter()
        .filter(|(k, v)| actual.get(*k).is_some_and(|a| a != *v))
        .map(|(k, _)| k)
        .collect();
    assert!(
        missing.is_empty() && extra.is_empty() && differ.is_empty(),
        "missing {missing:?}, extra {extra:?}, differ {differ:?}"
    );
}

fn run_without_platform(args: &[std::ffi::OsString]) -> Output {
    run_without_platform_with_config(args, None)
}

fn run_without_platform_with_config(args: &[std::ffi::OsString], config: Option<&Path>) -> Output {
    // A developer's APPDATA or executable-directory settings must not make
    // an allegedly unnamed profile test accidentally named.
    let isolated = config.is_none().then(|| scratch("isolated-settings"));
    let empty = isolated.as_ref().map(|dir| dir.join("ibcmd-rs.toml"));
    if let Some(path) = &empty {
        fs::write(path, "").unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command.args(args).env("PATH", "");
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("IBCMD_")
            || name.starts_with("V8")
            || name.starts_with("ONEC")
            || name.starts_with("JAVA_")
            || name.starts_with("JDK_")
            || name.starts_with("EDT_")
        {
            command.env_remove(key);
        }
    }
    if let Some(config) = config.or(empty.as_deref()) {
        command.env("IBCMD_RS_CONFIG", config);
    }
    command.output().expect("run platform-free ibcmd-rs")
}

#[test]
fn own_portable_import_files_stages_only_existing_module_on_both_profiles() {
    const OWNER: &str = "CommonModules/ФайловаяБазаПроверка.xml";
    const BODY: &str = "CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl";
    const UUID: &str = "6d1c2a0e-1cd0-4f00-9a00-000000000001";
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("selected-module");
        let source = dir.join("source");
        let template = fixtures().join(if modern {
            "tiny-source"
        } else {
            "empty-xml-8.3.27"
        });
        for (relative, bytes) in files(&template) {
            let path = source.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        if !modern {
            let path = source.join("Configuration.xml");
            let root = fs::read_to_string(&path).unwrap();
            fs::write(
                &path,
                root.replace(
                    "</ChildObjects>",
                    "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
                ),
            )
            .unwrap();
            let owner = fs::read_to_string(fixtures().join("tiny-source").join(OWNER)).unwrap();
            fs::create_dir_all(source.join(BODY).parent().unwrap()).unwrap();
            fs::write(
                source.join(OWNER),
                owner
                    .replace("version=\"2.21\"", "version=\"2.20\"")
                    .replace(
                        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                        "",
                    ),
            )
            .unwrap();
            fs::copy(fixtures().join("tiny-source").join(BODY), source.join(BODY)).unwrap();
        }
        let db = dir.join("base");
        let dbarg = db_path(&db);
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg.clone(),
            platform_arg.clone(),
            source.clone().into_os_string(),
        ]));
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "apply".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--dynamic=disable".into(),
        ]));
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        let before_rows = stored.config_rows("CONFIG").unwrap();
        assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(stored);
        let postgres_preimage = {
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            ibcmd_config_apply::snapshot::file::read_for_selected_stage(&mut session)
                .unwrap()
                .configuration
        };
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let sparse = dir.join("sparse");
        fs::create_dir_all(sparse.join(BODY).parent().unwrap()).unwrap();
        let original_owner = fs::read_to_string(source.join(OWNER)).unwrap();
        let changed_owner = original_owner.replace(
            "<Comment/>",
            "<Comment>unselected descriptor edit</Comment>",
        );
        fs::write(sparse.join(OWNER), &changed_owner).unwrap();
        let mut body = fs::read(source.join(BODY)).unwrap();
        body.extend_from_slice(b"\r\n// selected import\r\n");
        fs::write(sparse.join(BODY), &body).unwrap();
        let mut base = std::ffi::OsString::from("--base-dir=");
        base.push(&sparse);
        let args = vec![
            "infobase".into(),
            "config".into(),
            "import".into(),
            "files".into(),
            dbarg.clone(),
            platform_arg.clone(),
            base,
            "--partial".into(),
            BODY.into(),
        ];
        // A source owner with the wrong identity cannot stage a body into an
        // unrelated existing Config row, even with verification disabled.
        let wrong_owner = changed_owner.replace(UUID, "6d1c2a0e-1cd0-4f00-9a00-000000000002");
        fs::write(sparse.join(OWNER), wrong_owner).unwrap();
        let old_backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        let mut unchecked = args.clone();
        unchecked.insert(unchecked.len() - 1, "--no-check".into());
        assert!(!run_without_platform(&unchecked).status.success());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            old_backup
        );
        fs::write(sparse.join(OWNER), &changed_owner).unwrap();
        // Refusal must use the Params identity, not just a Config inventory.
        let dynamic = dir.join("dynamic-params-base");
        fs::create_dir(&dynamic).unwrap();
        fs::write(dynamic.join("1Cv8.1CD"), &before).unwrap();
        let mut params = ibcmd_filedb::FileDb::open(&dynamic)
            .unwrap()
            .config_rows("PARAMS")
            .unwrap();
        let mut alias = params.first().unwrap().clone();
        alias.file_name = "sample_DYNUPDATE_history".into();
        params.push(alias);
        ibcmd_filedb::open_for_write(&dynamic)
            .unwrap()
            .replace("PARAMS", &params)
            .unwrap();
        let dynamic_before = fs::read(dynamic.join("1Cv8.1CD")).unwrap();
        let dynamic_backup = fs::read(ibcmd_filedb::backup_file(&dynamic)).unwrap();
        let mut dynamic_args = args.clone();
        dynamic_args[4] = db_path(&dynamic);
        assert!(
            !run_without_platform(&dynamic_args).status.success(),
            "unresolved Params dynamic alias admitted"
        );
        assert_eq!(fs::read(dynamic.join("1Cv8.1CD")).unwrap(), dynamic_before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&dynamic)).unwrap(),
            dynamic_backup
        );
        let malformed = dir.join("zero-versions-count");
        fs::create_dir(&malformed).unwrap();
        fs::write(malformed.join("1Cv8.1CD"), &before).unwrap();
        let mut rows = before_rows.clone();
        let versions = rows
            .iter_mut()
            .find(|row| row.file_name == "versions")
            .unwrap();
        let plain = ibcmd_module_blob::inflate_raw(&versions.binary).unwrap();
        let mut text = String::from_utf8(plain).unwrap();
        let start = text.find("{1,").unwrap() + 3;
        let end = start + text[start..].find(',').unwrap();
        text.replace_range(start..end, "0");
        versions.binary = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
        versions.data_size = versions.binary.len() as u64;
        ibcmd_filedb::open_for_write(&malformed)
            .unwrap()
            .replace("CONFIG", &rows)
            .unwrap();
        let malformed_before = fs::read(malformed.join("1Cv8.1CD")).unwrap();
        let malformed_backup = fs::read(ibcmd_filedb::backup_file(&malformed)).unwrap();
        let mut malformed_args = args.clone();
        malformed_args[4] = db_path(&malformed);
        assert!(
            !run_without_platform(&malformed_args).status.success(),
            "zero versions count admitted"
        );
        assert_eq!(
            fs::read(malformed.join("1Cv8.1CD")).unwrap(),
            malformed_before
        );
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&malformed)).unwrap(),
            malformed_backup
        );
        ok(&run_without_platform(&args));
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert_eq!(stored.config_rows("CONFIG").unwrap(), before_rows);
        let staged = stored.config_rows("CONFIGSAVE").unwrap();
        let actual: std::collections::BTreeSet<_> =
            staged.iter().map(|row| row.file_name.as_str()).collect();
        let module_body = format!("{UUID}.0");
        assert_eq!(
            actual,
            [UUID, module_body.as_str(), "root", "version", "versions"]
                .into_iter()
                .collect()
        );
        assert_eq!(
            staged.iter().find(|r| r.file_name == UUID).unwrap().binary,
            before_rows
                .iter()
                .find(|r| r.file_name == UUID)
                .unwrap()
                .binary
        );
        let active_entries = before_rows
            .iter()
            .map(|row| (row.file_name.clone(), row.binary.clone()))
            .collect::<Vec<_>>();
        let mut effective = active_entries.iter().cloned().collect::<BTreeMap<_, _>>();
        effective.extend(
            staged
                .iter()
                .map(|row| (row.file_name.clone(), row.binary.clone())),
        );
        let old_versions = ibcmd_dump::mssql_dump::stored_config_versions(&active_entries).unwrap();
        let new_versions = ibcmd_dump::mssql_dump::stored_config_versions(
            &effective.into_iter().collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(old_versions.len(), new_versions.len());
        for (name, generation) in old_versions {
            if name == UUID || name == module_body {
                assert_ne!(generation, new_versions[&name]);
            } else {
                assert_eq!(generation, new_versions[&name]);
            }
        }
        drop(stored);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);
        exercise_postgres_selected(platform, &sparse, &[BODY], postgres_preimage, &staged);
        let exported = dir.join("export");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            dbarg.clone(),
            platform_arg.clone(),
            exported.clone().into_os_string(),
        ]));
        assert!(
            fs::read_to_string(exported.join(BODY))
                .unwrap()
                .contains("// selected import")
        );
        assert!(
            !fs::read_to_string(exported.join(OWNER))
                .unwrap()
                .contains("unselected descriptor edit")
        );
        let staged_file = fs::read(db.join("1Cv8.1CD")).unwrap();
        assert!(!run_without_platform(&args).status.success());
        let mut missing = args.clone();
        *missing.last_mut().unwrap() = "CommonModules/Absent/Ext/Module.bsl".into();
        ok(&run_without_platform(&missing));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), staged_file);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);

        // A listed measured descriptor expands to the bodies in its source
        // directory. Start from the same active configuration, not the
        // occupied stage, and verify the two selected files are reproduced.
        let second = dir.join("descriptor-base");
        fs::create_dir(&second).unwrap();
        fs::write(second.join("1Cv8.1CD"), &before).unwrap();
        let mut descriptor = args.clone();
        descriptor[4] = db_path(&second);
        *descriptor.last_mut().unwrap() = OWNER.into();
        ok(&run_without_platform(&descriptor));
        let mut stored = ibcmd_filedb::FileDb::open(&second).unwrap();
        assert_eq!(stored.config_rows("CONFIG").unwrap(), before_rows);
        assert_eq!(
            stored
                .config_rows("CONFIGSAVE")
                .unwrap()
                .iter()
                .map(|r| r.file_name.clone())
                .collect::<std::collections::BTreeSet<_>>(),
            actual.into_iter().map(str::to_owned).collect()
        );
        drop(stored);
        let descriptor_export = dir.join("descriptor-export");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(&second),
            platform_arg,
            descriptor_export.clone().into_os_string(),
        ]));
        assert!(
            fs::read_to_string(descriptor_export.join(OWNER))
                .unwrap()
                .contains("unselected descriptor edit")
        );
        assert!(
            fs::read_to_string(descriptor_export.join(BODY))
                .unwrap()
                .contains("// selected import")
        );
    }
}

fn exercise_postgres_selected(
    platform: &str,
    sparse: &Path,
    bodies: &[&str],
    preimage: ibcmd_config_apply::snapshot::ConfigurationSnapshot,
    file_stage: &[ibcmd_filedb::ConfigRow],
) {
    use selected_postgres::Case;
    for case in [
        Case::Complete,
        Case::UncountedNativeTail,
        Case::InvalidInventory,
        Case::ZeroVersionsCount,
        Case::NilGeneration,
        Case::SignedRoot,
        Case::DynamicParamsAlias,
        Case::InvalidRelation,
        Case::Occupied,
        Case::WrongCopiedCount,
        Case::WrongPostimage,
        Case::RolledBackCommit,
    ] {
        let (address, worker) = selected_postgres::start(preimage.clone(), case);
        let mut base = std::ffi::OsString::from("--base-dir=");
        base.push(sparse);
        let mut args = vec![
            "--telemetry".into(),
            "infobase".into(),
            "config".into(),
            "import".into(),
            "files".into(),
            "--dbms=PostgreSQL".into(),
            format!("--db-server={address}").into(),
            "--db-name=synthetic_selected".into(),
            "--db-user=synthetic".into(),
            "--db-pwd=synthetic".into(),
            format!("--platform={platform}").into(),
            base,
            "--partial".into(),
        ];
        args.extend(bodies.iter().map(std::ffi::OsString::from));
        let output = run_without_platform(&args);
        if matches!(case, Case::Complete | Case::UncountedNativeTail) {
            ok(&output);
        } else {
            assert!(!output.status.success(), "{case:?} unexpectedly succeeded");
        }
        let receipt = worker.join().unwrap();
        assert!(receipt.queries.iter().all(|query| {
            [
                "SELECT",
                "BEGIN",
                "LOCK TABLE",
                "SET LOCAL",
                "COPY public.\"configsave\"",
                "COMMIT",
                "ROLLBACK",
            ]
            .iter()
            .any(|prefix| query.starts_with(prefix))
        }));
        match case {
            Case::InvalidRelation => {
                assert_eq!(receipt.queries.len(), 1);
                assert!(receipt.copied.is_empty());
            }
            Case::Occupied
            | Case::InvalidInventory
            | Case::NilGeneration
            | Case::SignedRoot
            | Case::DynamicParamsAlias
            | Case::ZeroVersionsCount => {
                assert!(receipt.copied.is_empty());
                assert_eq!(receipt.queries.last().map(String::as_str), Some("ROLLBACK"));
            }
            _ => {
                assert_eq!(receipt.copied.len(), file_stage.len());
                for pg in receipt.copied {
                    let file = file_stage
                        .iter()
                        .find(|row| row.file_name == pg.name && row.part_no == pg.part)
                        .expect("unexpected selected PostgreSQL row");
                    if pg.name != "versions" {
                        assert_eq!(pg.bytes, file.binary);
                        assert_eq!(pg.data_size, file.data_size);
                    } else if case == Case::UncountedNativeTail {
                        assert_eq!(
                            selected_postgres::versions_count(&pg.bytes) + 1,
                            selected_postgres::versions_count(&file.binary)
                        );
                    }
                    assert_eq!(pg.attributes, file.attributes);
                }
                assert_eq!(
                    receipt.queries.last().map(String::as_str),
                    Some(
                        if matches!(
                            case,
                            Case::Complete | Case::UncountedNativeTail | Case::RolledBackCommit
                        ) {
                            "COMMIT"
                        } else {
                            "ROLLBACK"
                        }
                    )
                );
            }
        }
    }
}

#[test]
fn postgres_import_files_all_missing_partial_never_connects() {
    let root = scratch("postgres-selected-noop");
    let mut base = std::ffi::OsString::from("--base-dir=");
    base.push(&root.0);
    // No PostgreSQL service is needed to report a missing selection.
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "import".into(),
        "files".into(),
        "--dbms=PostgreSQL".into(),
        "--db-server=127.0.0.1:1".into(),
        "--db-name=synthetic_noop".into(),
        base,
        "--partial".into(),
        "CommonModules/Absent/Ext/Module.bsl".into(),
    ]));
}

fn ordinary_first_source(dir: &Path, modern: bool) -> PathBuf {
    let fixture = fixtures();
    let src = dir.join("source");
    let template = fixture.join(if modern {
        "tiny-source"
    } else {
        "empty-xml-8.3.27"
    });
    fs::create_dir_all(src.join("Languages")).unwrap();
    for entry in fs::read_dir(template.join("Languages")).unwrap() {
        let entry = entry.unwrap();
        if entry.path().extension().is_some_and(|ext| ext == "xml") {
            fs::copy(entry.path(), src.join("Languages").join(entry.file_name())).unwrap();
        }
    }
    let module = "CommonModules/ФайловаяБазаПроверка";
    fs::create_dir_all(src.join(module).join("Ext")).unwrap();
    let module_xml = format!("{module}.xml");
    let mut descriptor = fs::read_to_string(fixture.join("tiny-source").join(&module_xml)).unwrap();
    if !modern {
        descriptor = descriptor
            .replace("version=\"2.21\"", "version=\"2.20\"")
            .replace(
                " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                "",
            );
    }
    fs::write(src.join(&module_xml), descriptor).unwrap();
    fs::copy(
        fixture
            .join("tiny-source")
            .join(module)
            .join("Ext/Module.bsl"),
        src.join(module).join("Ext/Module.bsl"),
    )
    .unwrap();
    let root = fs::read_to_string(template.join("Configuration.xml")).unwrap();
    let mut children = String::new();
    if !modern {
        children.push_str("<CommonModule>ФайловаяБазаПроверка</CommonModule>");
    }
    children
        .push_str("<Catalog>CovTemplate</Catalog><Document>CovTemplate</Document></ChildObjects>");
    fs::write(
        src.join("Configuration.xml"),
        root.replace("</ChildObjects>", &children),
    )
    .unwrap();
    let coverage = fixture.join("../1c-fixtures/coverage").join(if modern {
        "8.5.1.1529/combined"
    } else {
        "8.3.27.2342"
    });
    for (family, older) in [("Catalogs", "catalogs"), ("Documents", "documents")] {
        let native = if modern {
            coverage.clone()
        } else {
            coverage.join(older)
        };
        fs::create_dir(src.join(family)).unwrap();
        fs::copy(
            native.join("native").join(family).join("CovTemplate.xml"),
            src.join(family).join("CovTemplate.xml"),
        )
        .unwrap();
    }
    src
}

#[path = "common/initial_commands.rs"]
mod initial_commands;
#[path = "common/initial_resources.rs"]
mod initial_resources;

#[test]
fn own_file_first_commands_xml_cf_on_both_profiles() {
    use ibcmd_filedb::{
        Cell, Field, FieldKind, IndexDefinition, IndexField, Mutation, TableDefinition,
    };
    use ibcmd_restructure::service_cache::{CACHE_E05C0074, rows::HELP_PROPS};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row, service_cache::rows::REGISTRY,
    };
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("initial-commands");
        let source = ordinary_first_source(&dir, modern);
        let root = source.join("Configuration.xml");
        let mut configuration = fs::read(&root).unwrap();
        let mut files = Vec::new();
        initial_commands::append(
            &fixtures(),
            &source,
            modern,
            true,
            &mut configuration,
            &mut files,
        );
        fs::write(root, configuration).unwrap();
        for (path, bytes) in files {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes.as_slice()).unwrap();
        }
        let module = source.join("CommonCommands/InitialCommandNative/Ext/CommandModule.bsl");
        fs::create_dir_all(module.parent().unwrap()).unwrap();
        fs::write(module, initial_commands::MODULE).unwrap();
        let picture = source.join("CommonPictures/InitialCommandPicture/Ext");
        fs::create_dir_all(picture.join("Picture")).unwrap();
        fs::write(
            picture.join("Picture/Picture.png"),
            ibcmd_1c_text::decode_base64_mime_lenient(initial_commands::PNG_BASE64).unwrap(),
        )
        .unwrap();
        let dialect = if modern { "2.21" } else { "2.20" };
        fs::write(picture.join("Picture.xml"),format!(r#"<?xml version="1.0" encoding="UTF-8"?><ExtPicture xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{dialect}"><Picture><xr:Abs>Picture.png</xr:Abs><xr:LoadTransparent>false</xr:LoadTransparent></Picture></ExtPicture>"#)).unwrap();
        let db = dir.join("base");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let create = |db: &Path| {
            ok(&run_without_platform(&[
                "--telemetry".into(),
                "infobase".into(),
                "create".into(),
                db_path(db),
                platform_arg.clone(),
                "--locale=en_US".into(),
                "--create-database".into(),
            ]))
        };
        let import = |db: &Path, source: &Path| {
            run_without_platform(&[
                "--telemetry".into(),
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(db),
                platform_arg.clone(),
                source.as_os_str().to_owned(),
            ])
        };
        let export = |db: &Path, output: &Path| {
            ok(&run_without_platform(&[
                "--telemetry".into(),
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(db),
                platform_arg.clone(),
                output.as_os_str().to_owned(),
            ]))
        };
        let args = |db: &Path| {
            [
                "--telemetry".into(),
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(db),
                platform_arg.clone(),
                "--dynamic=disable".into(),
            ]
        };
        let control = vec![vec![Cell::Binary(vec![0x90; 16])]];
        let definition = TableDefinition {
            name: "COMMANDCONTROL".into(),
            fields: vec![Field {
                name: "ID".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![IndexDefinition {
                name: "CONTROLKEY".into(),
                unique: true,
                fields: vec![IndexField {
                    name: "ID".into(),
                    length: 16,
                }],
            }],
        };
        let add_control = |db: &Path| {
            ibcmd_filedb::open_for_write(db)
                .unwrap()
                .mutate(&[Mutation::Define {
                    definition: &definition,
                    rows: &control,
                }])
                .unwrap();
        };
        let snapshot = |db: &Path| {
            let mut session = ibcmd_filedb::open_for_write(db).unwrap();
            ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration
        };
        let assets = [
            format!(
                "{}.2",
                uuid::Uuid::from_u128(initial_commands::COMMAND_BASE)
            ),
            format!("{}.0", uuid::Uuid::from_u128(initial_commands::PICTURE_ID)),
        ];
        let apply = |db: &Path| {
            let stage = snapshot(db);
            let before = fs::read(db.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args(db)));
            let backup = ibcmd_filedb::backup_file(db);
            assert_eq!(fs::read(&backup).unwrap(), before);
            let after = snapshot(db);
            assert!(after.staged.is_empty());
            for asset in &assets {
                let get = |rows: &[ibcmd_config_apply::snapshot::StoredRow]| {
                    rows.iter()
                        .find(|r| r.name == *asset)
                        .unwrap()
                        .bytes
                        .clone()
                };
                assert_eq!(get(&after.active), get(&stage.staged));
            }
            let params = after
                .params
                .iter()
                .filter(|r| r.name.ends_with(".si") || r.name == "DBNames")
                .map(|r| (r.name.clone(), inflate_complete_row(&r.bytes).unwrap()))
                .collect::<BTreeMap<_, _>>();
            let registry = ibcmd_restructure_engine::si::parse(&params[REGISTRY]).unwrap();
            let command = HelpProps::parse(&params[CACHE_E05C0074]).unwrap();
            let help = HelpProps::parse(&params[HELP_PROPS]).unwrap();
            for offset in 0..3 {
                let group =
                    uuid::Uuid::from_u128(initial_commands::GROUP_BASE + offset).to_string();
                let command_id =
                    uuid::Uuid::from_u128(initial_commands::COMMAND_BASE + offset).to_string();
                assert!(registry.records.iter().any(|r| r.uuid == group));
                assert!(registry.records.iter().any(|r| r.uuid == command_id));
                assert!(help.entries.iter().any(|r| r.key == group));
                assert!(command.entries.iter().any(|r| r.key == group));
                assert!(command.entries.iter().any(|r| r.key == command_id));
            }
            let active = fs::read(db.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args(db)));
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), active);
            assert_eq!(fs::read(backup).unwrap(), before);
            (params, after.published_schema)
        };
        create(&db);
        add_control(&db);
        ok(&import(&db, &source));
        let stage = dir.join("staged");
        export(&db, &stage);
        assert_eq!(
            fs::read(stage.join("CommonCommands/InitialCommandNative/Ext/CommandModule.bsl"))
                .unwrap(),
            initial_commands::MODULE
        );
        let expected = apply(&db);
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert_eq!(stored.rows("COMMANDCONTROL").unwrap(), control);
        assert_eq!(stored.verify_table_indexes("COMMANDCONTROL").unwrap(), 1);
        drop(stored);
        let active = dir.join("active");
        export(&db, &active);
        assert_same_tree(&stage, &active, &["ConfigDumpInfo.xml"]);
        let cf = dir.join("commands.cf");
        ok(&run_without_platform(&[
            "--telemetry".into(),
            "infobase".into(),
            "config".into(),
            "save".into(),
            db_path(&db),
            platform_arg.clone(),
            "--db".into(),
            cf.clone().into_os_string(),
        ]));
        let cfdb = dir.join("cf-db");
        create(&cfdb);
        ok(&run_without_platform(&[
            "--telemetry".into(),
            "infobase".into(),
            "config".into(),
            "load".into(),
            db_path(&cfdb),
            platform_arg.clone(),
            cf.into_os_string(),
        ]));
        assert_eq!(apply(&cfdb), expected);
        let cf_tree = dir.join("cf-tree");
        export(&cfdb, &cf_tree);
        assert_same_tree(&active, &cf_tree, &["ConfigDumpInfo.xml"]);

        let command_file = "CommonCommands/InitialCommandNamed.xml";
        let command_path = source.join(command_file);
        let named = fs::read_to_string(&command_path).unwrap();
        let set_group = |value: &str| {
            let xml = named.replace("CommandGroup.InitialGroupNamed", value);
            assert_ne!(xml, named);
            fs::write(&command_path, xml).unwrap();
        };
        let bad = dir.join("bad");
        create(&bad);
        let backup = ibcmd_filedb::backup_file(&bad);
        let before = fs::read(bad.join("1Cv8.1CD")).unwrap();
        let prior = fs::read(&backup).ok();
        let reject_group = |reference: &str| {
            set_group(reference);
            let rejected = import(&bad, &source);
            assert!(!rejected.status.success());
            assert_eq!(fs::read(bad.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(fs::read(&backup).ok(), prior);
            String::from_utf8_lossy(&rejected.stderr).into_owned()
        };

        // A live picture cannot be treated as a deleted command group.
        let picture_id = uuid::Uuid::from_u128(initial_commands::PICTURE_ID);
        let diagnostic = reject_group(&format!("0:{picture_id}"));
        assert!(
            diagnostic.contains(&format!(
                "owner 00000000-0000-0000-0000-000000901201 BasicCommand.Group: \
                 WrongKind {picture_id} (expected CommandGroup)"
            )),
            "{diagnostic}"
        );

        // The staged full export writes an absent Group as a bare UUID.
        // Verification must report both spellings when given a prefixed one.
        let missing = "00000000-0000-0000-0000-000000a90103";
        let prefixed = format!("0:{missing}");
        let diagnostic = reject_group(&prefixed);
        let path = format!("{command_file}: MetaDataObject/CommonCommand/Properties/Group:");
        assert!(
            diagnostic.lines().any(|line| {
                line.contains(&path)
                    && line.split_once(&prefixed).is_some_and(|(_, staged)| {
                        staged.contains(missing) && !staged.contains(&prefixed)
                    })
            }),
            "{diagnostic}"
        );

        // Bypass verification in this disposable database to exercise the
        // independent apply guard against an already stored unknown group.
        ok(&run_without_platform(&[
            "--telemetry".into(),
            "infobase".into(),
            "config".into(),
            "import".into(),
            db_path(&bad),
            platform_arg.clone(),
            "--no-verify".into(),
            source.as_os_str().to_owned(),
        ]));
        let before = fs::read(bad.join("1Cv8.1CD")).unwrap();
        let prior = fs::read(&backup).ok();
        let result = run_without_platform(&args(&bad));
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr)
                .contains("common command group is not a declared owner or native group")
        );
        assert_eq!(fs::read(bad.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(backup).ok(), prior);

        // Native XML with the bare UUID survives verified import and export.
        set_group(missing);
        let absent = dir.join("absent-group");
        create(&absent);
        ok(&import(&absent, &source));
        let exported = dir.join("absent-group-tree");
        export(&absent, &exported);
        let live = fs::read_to_string(stage.join(command_file)).unwrap();
        let expected = live.replace("CommandGroup.InitialGroupNamed", missing);
        assert_ne!(expected, live);
        assert_eq!(
            fs::read_to_string(exported.join(command_file)).unwrap(),
            expected
        );
    }
}
#[path = "common/owner_members.rs"]
mod owner_members;

#[path = "common/initial_constants.rs"]
mod initial_constants;

#[test]
fn own_file_first_constants_and_functional_options_on_both_profiles() {
    use ibcmd_filedb::{
        Cell, Field, FieldKind, IndexDefinition, IndexField, Mutation, TableDefinition, Timestamp,
    };
    // Independent native scalar and composite defaults, not the seed encoder.
    let defaults = vec![
        vec![Cell::Bool(false)],
        vec![Cell::String(String::new())],
        vec![Cell::Number("0".into())],
        vec![Cell::DateTime(Timestamp([0; 7]))],
        vec![Cell::String(String::new())],
        vec![Cell::String(String::new())],
        vec![Cell::Binary(vec![0; 16])],
        vec![Cell::Binary(vec![
            1, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0xef, 0xbb, 0xbf, 0x7b, 0x22, 0x55, 0x22, 0x7d,
        ])],
        vec![Cell::Binary(vec![0; 16])],
        vec![
            Cell::Binary(vec![1]),
            Cell::Binary(vec![0; 4]),
            Cell::Binary(vec![0; 16]),
        ],
        vec![
            Cell::Binary(vec![1]),
            Cell::Bool(false),
            Cell::String(String::new()),
            Cell::Binary(vec![0; 16]),
        ],
    ];
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("constants-first");
        let source = ordinary_first_source(&dir, modern);
        let root = source.join("Configuration.xml");
        let mut configuration = fs::read(&root).unwrap();
        let mut files = Vec::new();
        initial_constants::append(
            &fixtures(),
            &source,
            modern,
            true,
            &mut configuration,
            &mut files,
        );
        fs::write(root, configuration).unwrap();
        for (path, bytes) in files {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes.as_slice()).unwrap();
        }
        let db = dir.join("base");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let create = |path: &Path| {
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                db_path(path),
                platform_arg.clone(),
                "--locale=en_US".into(),
                "--create-database".into(),
            ]))
        };
        create(&db);
        let control = vec![vec![Cell::Binary(vec![0x49; 16])]];
        let definition = TableDefinition {
            name: "CONSTANTCONTROL".into(),
            fields: vec![Field {
                name: "ID".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![IndexDefinition {
                name: "CONTROLKEY".into(),
                unique: true,
                fields: vec![IndexField {
                    name: "ID".into(),
                    length: 16,
                }],
            }],
        };
        ibcmd_filedb::open_for_write(&db)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &control,
            }])
            .unwrap();
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            db_path(&db),
            platform_arg.clone(),
            source.clone().into_os_string(),
        ]));
        let staged = dir.join("staged");
        let export = |path: &Path, output: &Path| {
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(path),
                platform_arg.clone(),
                output.as_os_str().to_owned(),
            ]))
        };
        export(&db, &staged);
        let apply = |path: &Path| {
            let args = [
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(path),
                platform_arg.clone(),
                "--dynamic=disable".into(),
            ];
            let before = fs::read(path.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(ibcmd_filedb::backup_file(path)).unwrap(), before);
            let mut stored = ibcmd_filedb::FileDb::open(path).unwrap();
            assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
            let params = stored.config_rows("PARAMS").unwrap();
            let names = ibcmd_restructure::names::DbNames::parse_row(
                &params
                    .iter()
                    .find(|r| r.file_name == "DBNames")
                    .unwrap()
                    .binary,
            )
            .unwrap();
            for (i, values) in defaults.iter().enumerate() {
                let id = initial_constants::owner_id(i);
                let number = names.number_of(&id, "Const").unwrap();
                assert_eq!(names.number_of(&id, "Fld"), Some(number + 1));
                assert_eq!(number, 55 + 2 * i as u64);
                let table = stored
                    .tables()
                    .find(|table| table.name.eq_ignore_ascii_case(&format!("_Const{number}")))
                    .unwrap()
                    .name
                    .clone();
                let descriptor = stored.table(&table).unwrap();
                assert!(descriptor.fields.iter().all(|f| !f.nullable));
                let field = descriptor.fields.last().unwrap();
                assert_eq!(
                    (field.name.as_str(), field.kind, field.length),
                    ("_RECORDKEY", FieldKind::Binary, 1)
                );
                assert_eq!(descriptor.indexes.len(), 1);
                assert!(descriptor.indexes[0].unique);
                assert_eq!(
                    descriptor.indexes[0].fields,
                    vec![IndexField {
                        name: "_RECORDKEY".into(),
                        length: 1
                    }]
                );
                let rows = stored.rows(&table).unwrap();
                let mut expected = values.clone();
                expected.push(Cell::Binary(vec![0x31]));
                assert_eq!(rows, vec![expected], "singleton {i}");
                assert_eq!(stored.verify_table_indexes(&table).unwrap(), 1);
            }
            drop(stored);
            let published = fs::read(path.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(path.join("1Cv8.1CD")).unwrap(), published);
            assert_eq!(fs::read(ibcmd_filedb::backup_file(path)).unwrap(), before);
            params
        };
        let params = apply(&db);
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert_eq!(stored.rows("CONSTANTCONTROL").unwrap(), control);
        assert_eq!(stored.verify_table_indexes("CONSTANTCONTROL").unwrap(), 1);
        drop(stored);
        let active = dir.join("active");
        export(&db, &active);
        assert_same_tree(&staged, &active, &["ConfigDumpInfo.xml"]);
        let cf = dir.join("constants.cf");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "save".into(),
            db_path(&db),
            platform_arg.clone(),
            "--db".into(),
            cf.clone().into_os_string(),
        ]));
        let cfdb = dir.join("cf-base");
        create(&cfdb);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "load".into(),
            db_path(&cfdb),
            platform_arg.clone(),
            cf.into_os_string(),
        ]));
        let cf_params = apply(&cfdb);
        for row in params
            .iter()
            .filter(|r| r.file_name.ends_with(".si") || r.file_name == "DBNames")
        {
            let copied = cf_params
                .iter()
                .find(|r| r.file_name == row.file_name)
                .unwrap();
            assert_eq!(
                ibcmd_restructure::names::inflate(&row.binary).unwrap(),
                ibcmd_restructure::names::inflate(&copied.binary).unwrap(),
                "{}",
                row.file_name
            );
        }
        let cf_export = dir.join("cf-export");
        export(&cfdb, &cf_export);
        assert_same_tree(&active, &cf_export, &["ConfigDumpInfo.xml"]);
        // A fully staged option with a valid but non-Boolean location must
        // fail in the own apply route without changing its file or backup.
        let descriptor = source.join("FunctionalOptions/GeneratedOptionA.xml");
        let xml = fs::read_to_string(&descriptor).unwrap().replace(
            "<Location>Constant.GeneratedFlag</Location>",
            "<Location>Constant.GeneratedText</Location>",
        );
        fs::write(descriptor, xml).unwrap();
        let bad = dir.join("bad-option");
        create(&bad);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            db_path(&bad),
            platform_arg.clone(),
            source.into_os_string(),
        ]));
        let before = fs::read(bad.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&bad);
        let prior = fs::read(&backup).ok();
        let result = run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "apply".into(),
            db_path(&bad),
            platform_arg.clone(),
            "--dynamic=disable".into(),
        ]);
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr)
                .contains("functional option requires a boolean store")
        );
        assert_eq!(fs::read(bad.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(backup).ok(), prior);
    }
}

#[test]
fn own_file_first_common_resources_xml_and_cf_on_both_profiles() {
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use ibcmd_restructure::service_cache::rows::REGISTRY;
    use std::sync::Arc;
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("own-first-common-resources");
        let source = ordinary_first_source(&dir, modern);
        let root = source.join("Configuration.xml");
        let mut configuration = fs::read(&root).unwrap();
        let mut files = vec![(root, Arc::new(configuration.clone()))];
        initial_resources::append(&fixtures(), &source, modern, &mut configuration, &mut files);
        for (path, bytes) in files {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes.as_slice()).unwrap();
        }
        // Exercise the exact zero-byte scalar wrapper as a distinct template.
        let empty_owner = uuid::Uuid::from_u128(0xd106);
        let source_root = source.join("Configuration.xml");
        let configuration = fs::read_to_string(&source_root).unwrap().replace(
            "</ChildObjects>",
            "<CommonTemplate>InitialEmptyBinary</CommonTemplate></ChildObjects>",
        );
        let fixture = if modern { "8.5.1.1150" } else { "8.3.27.2214" };
        let mut configuration = configuration;
        let mut add = |corpus: &str, name: &str| {
            let resource = fixtures()
                .join("../1c-fixtures/coverage")
                .join(fixture)
                .join(corpus)
                .join("native/CommonTemplates");
            let xml = fs::read(resource.join(format!("{name}.xml"))).unwrap();
            let owner = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&xml)
                .unwrap()
                .object()
                .unwrap()
                .attr("uuid")
                .unwrap()
                .to_owned();
            let body_path = format!("CommonTemplates/{name}/Ext/Template.xml");
            fs::write(source.join(format!("CommonTemplates/{name}.xml")), &xml).unwrap();
            fs::create_dir_all(source.join(&body_path).parent().unwrap()).unwrap();
            let bytes = fs::read(resource.join(name).join("Ext/Template.xml")).unwrap();
            fs::write(source.join(&body_path), &bytes).unwrap();
            configuration = configuration.replace(
                "</ChildObjects>",
                &format!("<CommonTemplate>{name}</CommonTemplate></ChildObjects>"),
            );
            (format!("{owner}.0"), owner, body_path, bytes)
        };
        let sheet = "CovMxlFontValue00";
        let schema = "CovEnglishComposition";
        let (sheet_body, owner, sheet_xml, template) = add("corpus-mxl-font-merge-values", sheet);
        let (schema_body, schema_owner, schema_xml, schema_source) =
            add("corpus-english-composition", schema);
        let drawing = "CovGraphicalSchemaPng";
        let (drawing_body, drawing_owner, drawing_xml, drawing_source) =
            add("corpus-graphical-schema-image", drawing);
        let drawing_image =
            format!("CommonTemplates/{drawing}/Ext/Template/Items/Probe/Picture.png");
        let image = fs::read(
            fixtures()
                .join("../1c-fixtures/coverage")
                .join(fixture)
                .join("corpus-graphical-schema-image/native")
                .join(&drawing_image),
        )
        .unwrap();
        fs::create_dir_all(source.join(&drawing_image).parent().unwrap()).unwrap();
        fs::write(source.join(&drawing_image), &image).unwrap();
        let empty_profile = if modern { "8.5.1.1150" } else { "8.3.27.2342" };
        let mut no_bodies = Vec::new();
        for kind in ["HTMLDocument", "AddIn", "DataCompositionAppearanceTemplate"] {
            let name = format!("CovTemplateType_{kind}");
            let path = format!("CommonTemplates/{name}.xml");
            let xml = fs::read(
                fixtures()
                    .join("../1c-fixtures/coverage")
                    .join(empty_profile)
                    .join("commontemplates/native")
                    .join(&path),
            )
            .unwrap();
            let uuid = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&xml)
                .unwrap()
                .object()
                .unwrap()
                .attr("uuid")
                .unwrap()
                .to_owned();
            fs::write(source.join(path), xml).unwrap();
            configuration = configuration.replace(
                "</ChildObjects>",
                &format!("<CommonTemplate>{name}</CommonTemplate></ChildObjects>"),
            );
            no_bodies.push((name, uuid));
        }
        fs::write(&source_root, configuration).unwrap();
        let empty_descriptor = fs::read_to_string(source.join("CommonTemplates/InitialBinary.xml"))
            .unwrap()
            .replace(
                &uuid::Uuid::from_u128(0xd103).to_string(),
                &empty_owner.to_string(),
            )
            .replace("InitialBinary", "InitialEmptyBinary");
        fs::write(
            source.join("CommonTemplates/InitialEmptyBinary.xml"),
            empty_descriptor,
        )
        .unwrap();
        let png = ibcmd_1c_text::decode_base64_mime_lenient("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a3YQAAAAASUVORK5CYII=").unwrap();
        let dialect = if modern { "2.21" } else { "2.20" };
        for (name, transparent, pixel) in [
            ("InitialPicture", false, ""),
            ("InitialPictureTransparent", true, ""),
            (
                "InitialPicturePixel",
                true,
                r#"<xr:TransparentPixel x="0" y="0"/>"#,
            ),
        ] {
            let picture = source.join(format!("CommonPictures/{name}/Ext"));
            fs::create_dir_all(picture.join("Picture")).unwrap();
            fs::write(picture.join("Picture/Picture.png"), &png).unwrap();
            fs::write(picture.join("Picture.xml"), format!(r#"<?xml version="1.0" encoding="UTF-8"?><ExtPicture xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{dialect}"><Picture><xr:Abs>Picture.png</xr:Abs><xr:LoadTransparent>{transparent}</xr:LoadTransparent>{pixel}</Picture></ExtPicture>"#)).unwrap();
        }
        let mut text_payload = b"\xef\xbb\xbf".to_vec();
        text_payload.extend(std::iter::repeat_n(b'Z', 2_400_000));
        text_payload.extend_from_slice(b"\r\n");
        let mut binary_payload = vec![0; 1_800_000];
        binary_payload.extend_from_slice(b"\xff\x01");
        for (path, payload) in [
            (
                "CommonTemplates/InitialText/Ext/Template.txt",
                text_payload.as_slice(),
            ),
            (
                "CommonTemplates/InitialBinary/Ext/Template.bin",
                binary_payload.as_slice(),
            ),
            ("CommonTemplates/InitialEmptyBinary/Ext/Template.bin", &[]),
        ] {
            let path = source.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, payload).unwrap();
        }
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let create = |db: &Path| {
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                db_path(db),
                platform_arg.clone(),
                "--locale=en_US".into(),
                "--create-database".into(),
            ]))
        };
        let export = |db: &Path, output: &Path| {
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(db),
                platform_arg.clone(),
                output.as_os_str().to_owned(),
            ]))
        };
        let apply = |db: &Path| {
            let before = fs::read(db.join("1Cv8.1CD")).unwrap();
            let staged_rows = ibcmd_filedb::FileDb::open(db)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap();
            let staged_sheet = staged_rows
                .iter()
                .find(|r| r.file_name == sheet_body)
                .unwrap();
            let staged_drawing = staged_rows
                .iter()
                .find(|r| r.file_name == drawing_body)
                .unwrap();
            let staged_schema = staged_rows
                .iter()
                .find(|r| r.file_name == schema_body)
                .unwrap();
            // Exercise the retained-body gate with the database's own packed
            // descriptor and body. An unchanged copy is distinct from editing
            // this schema as if it were a scalar template.
            use ibcmd_restructure_engine::restructure::bootstrap::{
                BootstrapProfile, retained_scalar_template_kind, validate_retained_template_copy,
            };
            let (profile, compat) = if modern {
                (BootstrapProfile::Platform85, 80501)
            } else {
                (BootstrapProfile::Platform83, 80327)
            };
            let descriptor = &staged_rows
                .iter()
                .find(|r| r.file_name == schema_owner)
                .unwrap()
                .binary;
            let suffix = schema_body.split_once('.').unwrap().1;
            validate_retained_template_copy(
                profile,
                compat,
                &schema_owner,
                descriptor,
                suffix,
                &staged_schema.binary,
            )
            .unwrap();
            assert!(
                validate_retained_template_copy(
                    profile,
                    compat,
                    &owner,
                    descriptor,
                    suffix,
                    &staged_schema.binary
                )
                .is_err()
            );
            assert!(
                validate_retained_template_copy(
                    profile,
                    compat,
                    &schema_owner,
                    descriptor,
                    suffix,
                    &staged_sheet.binary
                )
                .is_err()
            );
            assert!(
                retained_scalar_template_kind(profile, compat, &schema_owner, descriptor).is_err()
            );
            assert!(
                inflate_complete_row(&staged_sheet.binary)
                    .unwrap()
                    .starts_with(b"MOXCEL")
            );
            let args = [
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(db),
                platform_arg.clone(),
                "--dynamic=disable".into(),
            ];
            ok(&run_without_platform(&args));
            let backup = ibcmd_filedb::backup_file(db);
            assert_eq!(fs::read(&backup).unwrap(), before);
            let mut session = ibcmd_filedb::open_for_write(db).unwrap();
            let snapshot = ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration;
            drop(session);
            assert!(snapshot.staged.is_empty());
            let params = snapshot
                .params
                .iter()
                .filter(|row| row.name.ends_with(".si") || row.name == "DBNames")
                .map(|row| (row.name.clone(), inflate_complete_row(&row.bytes).unwrap()))
                .collect::<BTreeMap<_, _>>();
            let registry = ibcmd_restructure_engine::si::parse(&params[REGISTRY]).unwrap();
            for (name, id) in &no_bodies {
                assert!(
                    registry
                        .records
                        .iter()
                        .any(|r| &r.uuid == id && &r.name == name)
                );
                assert!(snapshot.active.iter().any(|r| &r.name == id));
                assert!(!snapshot.active.iter().any(|r| r.name == format!("{id}.0")));
            }
            for (id, name, staged) in [
                (&owner, sheet, staged_sheet),
                (&schema_owner, schema, staged_schema),
                (&drawing_owner, drawing, staged_drawing),
            ] {
                assert!(
                    registry
                        .records
                        .iter()
                        .any(|r| &r.uuid == id && r.name == name)
                );
                assert_eq!(
                    snapshot
                        .active
                        .iter()
                        .find(|r| r.name == staged.file_name)
                        .unwrap()
                        .bytes,
                    staged.binary
                );
            }
            for (_, _, name, id) in initial_resources::RESOURCES {
                let uuid = uuid::Uuid::from_u128(id).to_string();
                assert!(
                    registry
                        .records
                        .iter()
                        .any(|row| row.uuid == uuid && row.name == name)
                );
                assert!(
                    snapshot
                        .active
                        .iter()
                        .any(|row| row.name == format!("{uuid}.0"))
                );
            }
            let active = fs::read(db.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), active);
            assert_eq!(fs::read(backup).unwrap(), before);
            (params, snapshot.published_schema)
        };
        let db = dir.join("xml-db");
        create(&db);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            db_path(&db),
            platform_arg.clone(),
            source.into_os_string(),
        ]));
        let staged = dir.join("staged");
        export(&db, &staged);
        assert_eq!(
            fs::read(staged.join("CommonTemplates/InitialText/Ext/Template.txt")).unwrap(),
            text_payload
        );
        assert_eq!(
            fs::read(staged.join("CommonTemplates/InitialBinary/Ext/Template.bin")).unwrap(),
            binary_payload
        );
        assert_eq!(
            fs::read(staged.join("CommonTemplates/InitialEmptyBinary/Ext/Template.bin")).unwrap(),
            Vec::<u8>::new()
        );
        assert_eq!(fs::read(staged.join(&sheet_xml)).unwrap(), template);
        assert_eq!(fs::read(staged.join(&schema_xml)).unwrap(), schema_source);
        assert_eq!(fs::read(staged.join(&drawing_xml)).unwrap(), drawing_source);
        assert_eq!(fs::read(staged.join(&drawing_image)).unwrap(), image);
        let expected_service = apply(&db);
        let active = dir.join("active");
        export(&db, &active);
        assert_same_tree(&staged, &active, &["ConfigDumpInfo.xml"]);
        let cf = dir.join("resources.cf");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "save".into(),
            db_path(&db),
            platform_arg.clone(),
            "--db".into(),
            cf.clone().into_os_string(),
        ]));
        let cfdb = dir.join("cf-db");
        create(&cfdb);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "load".into(),
            db_path(&cfdb),
            platform_arg.clone(),
            cf.into_os_string(),
        ]));
        assert_eq!(apply(&cfdb), expected_service);
        let exported = dir.join("cf-export");
        export(&cfdb, &exported);
        assert_same_tree(&active, &exported, &["ConfigDumpInfo.xml"]);
    }
}

#[test]
fn own_selected_scalar_templates_stage_and_apply_on_both_profiles() {
    use selected_scalar_templates::{CHANGED, INITIAL, TEMPLATES};
    use std::{collections::BTreeSet, sync::Arc};
    let run_selected = |request: &[std::ffi::OsString]| {
        let mut command = vec!["--telemetry".into()];
        command.extend_from_slice(request);
        run_without_platform(&command)
    };
    for (platform, modern) in [
        ("8.5.1.1150", true),
        ("8.3.27.2214", false),
        ("8.5.1.1529", true),
    ] {
        let dir = scratch("selected-templates");
        let source = ordinary_first_source(&dir, modern);
        let root = source.join("Configuration.xml");
        let mut configuration = fs::read(&root).unwrap();
        let mut descriptors = vec![(root, Arc::new(configuration.clone()))];
        selected_scalar_templates::append(
            &fixtures(),
            &source,
            modern,
            &mut configuration,
            &mut descriptors,
        );
        for (path, bytes) in descriptors {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes.as_slice()).unwrap();
        }
        let sparse = dir.join("sparse");
        let mut selected_paths = Vec::new();
        for (i, (name, _, extension, _)) in TEMPLATES.iter().enumerate() {
            let owner = format!("CommonTemplates/{name}.xml");
            let body = format!("CommonTemplates/{name}/Ext/Template.{extension}");
            fs::create_dir_all(source.join(&body).parent().unwrap()).unwrap();
            fs::write(source.join(&body), INITIAL[i]).unwrap();
            fs::create_dir_all(sparse.join(&body).parent().unwrap()).unwrap();
            fs::write(sparse.join(&body), CHANGED[i]).unwrap();
            let original = fs::read_to_string(source.join(&owner)).unwrap();
            fs::write(
                sparse.join(&owner),
                original.replace(
                    "<Comment/>",
                    "<Comment>unselected descriptor edit</Comment>",
                ),
            )
            .unwrap();
            selected_paths.push(body);
        }
        let db = dir.join("base");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let dbarg = db_path(&db);
        ok(&run_selected(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        ok(&run_selected(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg.clone(),
            platform_arg.clone(),
            source.clone().into_os_string(),
        ]));
        let apply = [
            "infobase".into(),
            "config".into(),
            "apply".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--dynamic=disable".into(),
        ];
        ok(&run_selected(&apply));
        // Preserve an unrelated physical row under the existing-change
        // context's complete application-table proof.
        let control = ibcmd_filedb::TableDefinition {
            name: "SELECTEDCONTROL".into(),
            fields: vec![ibcmd_filedb::Field {
                name: "ID".into(),
                kind: ibcmd_filedb::FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![],
        };
        let retained = vec![vec![ibcmd_filedb::Cell::Binary(vec![0x91; 16])]];
        ibcmd_filedb::open_for_write(&db)
            .unwrap()
            .mutate(&[ibcmd_filedb::Mutation::Define {
                definition: &control,
                rows: &retained,
            }])
            .unwrap();
        let read_snapshot = || {
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration
        };
        let before = read_snapshot();
        assert!(before.staged.is_empty());
        let file_before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let mut base = std::ffi::OsString::from("--base-dir=");
        base.push(&sparse);
        let mut args = vec![
            "infobase".into(),
            "config".into(),
            "import".into(),
            "files".into(),
            dbarg.clone(),
            platform_arg.clone(),
            base,
            "--partial".into(),
        ];
        let import_prefix = args.len();
        args.extend(selected_paths.iter().map(std::ffi::OsString::from));
        let text_only = platform == "8.5.1.1150";
        let previous_backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        let text_owner = sparse.join("CommonTemplates/SelectedText.xml");
        let correct = fs::read_to_string(&text_owner).unwrap();
        for invalid in [
            correct.replace(
                "<TemplateType>TextDocument</TemplateType>",
                "<TemplateType>BinaryData</TemplateType>",
            ),
            correct.replace(
                &uuid::Uuid::from_u128(TEMPLATES[0].3).to_string(),
                &uuid::Uuid::from_u128(TEMPLATES[1].3).to_string(),
            ),
        ] {
            assert_ne!(invalid, correct);
            fs::write(&text_owner, invalid).unwrap();
            let mut unchecked = args.clone();
            unchecked.insert(8, "--no-check".into());
            assert!(!run_selected(&unchecked).status.success());
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), file_before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
                previous_backup
            );
        }
        fs::write(&text_owner, &correct).unwrap();
        let mut descriptor = args[..8].to_vec();
        descriptor.push("CommonTemplates/SelectedText.xml".into());
        assert!(!run_selected(&descriptor).status.success());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), file_before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            previous_backup
        );
        if text_only {
            // A mixed request containing binary data must fail atomically.
            assert!(!run_selected(&args).status.success());
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), file_before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
                previous_backup
            );
            args.truncate(import_prefix + 1);
            selected_paths.truncate(1);
        }
        ok(&run_selected(&args));
        let staged = read_snapshot();
        assert_eq!(staged.active, before.active);
        assert_eq!(staged.params, before.params);
        assert_eq!(staged.files, before.files);
        assert_eq!(staged.published_schema, before.published_schema);
        let mut expected = BTreeSet::from([
            "root".to_owned(),
            "version".to_owned(),
            "versions".to_owned(),
        ]);
        for (_, _, _, id) in TEMPLATES.into_iter().take(selected_paths.len()) {
            let uuid = uuid::Uuid::from_u128(id).to_string();
            expected.insert(uuid.clone());
            expected.insert(format!("{uuid}.0"));
            assert_eq!(
                staged.staged.iter().find(|r| r.name == uuid).unwrap().bytes,
                before.active.iter().find(|r| r.name == uuid).unwrap().bytes
            );
        }
        assert_eq!(
            staged
                .staged
                .iter()
                .map(|r| r.name.clone())
                .collect::<BTreeSet<_>>(),
            expected
        );
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            file_before
        );
        let file_stage = ibcmd_filedb::FileDb::open(&db)
            .unwrap()
            .config_rows("CONFIGSAVE")
            .unwrap();
        if !text_only {
            exercise_postgres_selected(
                platform,
                &sparse,
                &selected_paths
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                before.clone(),
                &file_stage,
            );
        }
        let staged_file = fs::read(db.join("1Cv8.1CD")).unwrap();
        assert!(!run_selected(&args).status.success());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), staged_file);
        // A complete source-stage receipt cannot authorize a substituted
        // physical body or absent owner in a later independent apply.
        for invalid in ["body", "owner"] {
            let bad = dir.join(format!("refuse-{invalid}"));
            fs::create_dir(&bad).unwrap();
            fs::write(bad.join("1Cv8.1CD"), &staged_file).unwrap();
            let owner = uuid::Uuid::from_u128(TEMPLATES[0].3).to_string();
            let name = format!("{owner}.0");
            let mut rows = ibcmd_filedb::FileDb::open(&bad)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap();
            if invalid == "body" {
                let row = rows.iter_mut().find(|r| r.file_name == name).unwrap();
                row.binary.push(0);
                row.data_size = row.binary.len() as u64;
            } else {
                rows.retain(|r| r.file_name != owner);
            }
            ibcmd_filedb::open_for_write(&bad)
                .unwrap()
                .replace("CONFIGSAVE", &rows)
                .unwrap();
            let raw = fs::read(bad.join("1Cv8.1CD")).unwrap();
            let backup = fs::read(ibcmd_filedb::backup_file(&bad)).unwrap();
            let mut arguments = apply.clone();
            arguments[3] = db_path(&bad);
            assert!(!run_selected(&arguments).status.success());
            assert_eq!(fs::read(bad.join("1Cv8.1CD")).unwrap(), raw);
            assert_eq!(fs::read(ibcmd_filedb::backup_file(&bad)).unwrap(), backup);
        }
        ok(&run_selected(&apply));
        let after = read_snapshot();
        assert!(after.staged.is_empty());
        assert_eq!(after.params, before.params);
        assert_eq!(after.published_schema, before.published_schema);
        assert_eq!(after.schema_storage, before.schema_storage);
        assert_eq!(
            ibcmd_filedb::FileDb::open(&db)
                .unwrap()
                .rows("SELECTEDCONTROL")
                .unwrap(),
            retained
        );
        assert!(
            before
                .active
                .iter()
                .filter(|r| !expected.contains(&r.name))
                .all(|r| after.active.contains(r))
        );
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            staged_file
        );
        let export = dir.join("export");
        ok(&run_selected(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            dbarg.clone(),
            platform_arg.clone(),
            export.clone().into_os_string(),
        ]));
        for (i, (name, _, extension, _)) in TEMPLATES.iter().enumerate() {
            assert_eq!(
                fs::read(export.join(format!("CommonTemplates/{name}/Ext/Template.{extension}")))
                    .unwrap(),
                if i < selected_paths.len() {
                    CHANGED[i]
                } else {
                    INITIAL[i]
                }
            );
            assert!(
                !fs::read_to_string(export.join(format!("CommonTemplates/{name}.xml")))
                    .unwrap()
                    .contains("unselected descriptor edit")
            );
        }
        let committed = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&run_selected(&apply));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), committed);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            staged_file
        );

        // Reimport only the already published text. Check before apply as well:
        // a spurious CONFIGSAVE would otherwise be hidden by a consuming apply.
        let text_only = &args[..import_prefix + 1];
        for request in [text_only, apply.as_slice()] {
            ok(&run_selected(request));
            assert!(read_snapshot().staged.is_empty());
            assert!(fs::read(db.join("1Cv8.1CD")).unwrap() == committed);
            assert!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap() == staged_file);
        }

        // Where binary selection is supported, one actual change alongside
        // unchanged text must publish only the binary owner and body.
        if let Some(binary) = selected_paths.get(1) {
            fs::write(sparse.join(binary), INITIAL[1]).unwrap();
            ok(&run_selected(&args[..import_prefix + 2]));
            let id = uuid::Uuid::from_u128(TEMPLATES[1].3).to_string();
            assert_eq!(
                read_snapshot()
                    .staged
                    .into_iter()
                    .map(|row| row.name)
                    .collect::<BTreeSet<_>>(),
                BTreeSet::from([
                    "root".into(),
                    "version".into(),
                    "versions".into(),
                    format!("{id}.0"),
                    id,
                ])
            );
            ok(&run_selected(&apply));
            assert!(read_snapshot().staged.is_empty());
        }

        // The reverse text edit must still be admitted after the no-op.
        fs::write(sparse.join(&selected_paths[0]), INITIAL[0]).unwrap();
        ok(&run_selected(text_only));
        ok(&run_selected(&apply));
        assert!(read_snapshot().staged.is_empty());
        let restored = dir.join("restored");
        ok(&run_selected(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            dbarg,
            platform_arg,
            restored.clone().into_os_string(),
        ]));
        for (i, path) in selected_paths.iter().take(2).enumerate() {
            assert_eq!(fs::read(restored.join(path)).unwrap(), INITIAL[i]);
        }
    }
}

#[test]
fn own_file_existing_enum_value_order_roundtrip() {
    use ibcmd_filedb::{Cell, FileDb, Mutation, TableDefinition};
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use ibcmd_restructure::service_cache::{DB_NAMES, DB_NAMES_VERSION, rows};
    use ibcmd_xml::config_dump_info::ConfigDumpInfo;
    const ENUM: &str = "Enums/CovTemplate.xml";
    let write = |root: &Path, relative: &str, content: &[u8]| {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    for (profile, empty) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-enum-order");
        let db = dir.join("db");
        let platform = std::ffi::OsString::from(format!("--platform={profile}"));
        let mut data = std::ffi::OsString::from("--data=");
        data.push(dir.join("data"));
        let run = |mut args: Vec<std::ffi::OsString>| {
            args.extend([db_path(&db), platform.clone(), data.clone()]);
            run_without_platform(&args)
        };
        let import = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "import".into(),
                path.as_os_str().into(),
            ])
        };
        let apply = || {
            run(vec![
                "infobase".into(),
                "config".into(),
                "apply".into(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let export = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "export".into(),
                path.as_os_str().into(),
            ])
        };
        let source = dir.join("source");
        let empty = fixtures().join(empty);
        let root = fs::read_to_string(empty.join("Configuration.xml")).unwrap();
        write(
            &source,
            "Configuration.xml",
            root.replace("</ChildObjects>", "<Enum>CovTemplate</Enum></ChildObjects>")
                .as_bytes(),
        );
        for (name, bytes) in files(&empty.join("Languages")) {
            write(&source, &format!("Languages/{name}"), &bytes);
        }
        let public = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{profile}/combined/native"
        ));
        let template = fs::read_to_string(public.join(ENUM)).unwrap();
        let mut values = String::new();
        for (name, id) in [("Третий", 3_u128), ("Первый", 1), ("Второй", 2)] {
            values.push_str(&format!("<EnumValue uuid=\"{}\"><Properties><Name>{name}</Name><Synonym/><Comment/>{}</Properties></EnumValue>",uuid::Uuid::from_u128(0xee0+id),if profile.starts_with("8.5") {"<Color>pal:Red</Color>"} else {""}));
        }
        assert_eq!(template.matches("<ChildObjects/>").count(), 1);
        write(
            &source,
            ENUM,
            template
                .replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>{values}</ChildObjects>"),
                )
                .as_bytes(),
        );
        ok(&run(vec![
            "infobase".into(),
            "create".into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&import(&source));
        ok(&apply());
        let baseline = dir.join("baseline");
        ok(&export(&baseline));
        let mut initial = files(&baseline);
        initial.remove("ConfigDumpInfo.xml");
        let xml = std::str::from_utf8(&initial[ENUM]).unwrap();
        let positions: Vec<_> = xml
            .match_indices("<EnumValue uuid=\"")
            .map(|(at, _)| at)
            .collect();
        assert_eq!(positions.len(), 3);
        let end =
            positions[2] + xml[positions[2]..].find("</EnumValue>").unwrap() + "</EnumValue>".len();
        let ranges: Vec<_> = positions
            .iter()
            .map(|&at| at..at + xml[at..].find("</EnumValue>").unwrap() + "</EnumValue>".len())
            .collect();
        let gap = &xml[ranges[0].end..ranges[1].start];
        assert_eq!(gap, &xml[ranges[1].end..ranges[2].start]);
        let reordered = format!(
            "{}{}{gap}{}{gap}{}{}",
            &xml[..positions[0]],
            &xml[ranges[1].clone()],
            &xml[ranges[2].clone()],
            &xml[ranges[0].clone()],
            &xml[end..]
        );
        let edited = dir.join("edited");
        let mut expected = initial.clone();
        expected.insert(ENUM.into(), reordered.into_bytes());
        for (name, bytes) in &expected {
            write(&edited, name, bytes);
        }
        let mut reader = FileDb::open(&db).unwrap();
        let tables: Vec<_> = reader
            .tables()
            .filter(|table| table.name.to_ascii_lowercase().starts_with("_enum"))
            .map(|table| table.name.clone())
            .collect();
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        let unrelated = |reader: &mut FileDb| {
            let definitions = reader
                .tables()
                .filter(|t| {
                    t.name != *table
                        && !matches!(
                            t.name.as_str(),
                            "CONFIG" | "CONFIGSAVE" | "PARAMS" | "FILES"
                        )
                })
                .map(|t| TableDefinition {
                    name: t.name.clone(),
                    fields: t.fields.clone(),
                    indexes: t.indexes.clone(),
                })
                .collect::<Vec<_>>();
            definitions
                .into_iter()
                .map(|definition| {
                    let data = reader.rows(&definition.name).unwrap();
                    let indexes = reader.verify_table_indexes(&definition.name).unwrap();
                    (definition.name.clone(), (definition, data, indexes))
                })
                .collect::<BTreeMap<_, _>>()
        };
        let identities = |root: &Path| {
            let mut dump =
                ConfigDumpInfo::parse(&fs::read(root.join("ConfigDumpInfo.xml")).unwrap()).unwrap();
            for entry in &mut dump.entries {
                entry.config_version.clear();
                entry.children.sort_by(|a, b| a.id.cmp(&b.id));
            }
            dump.entries.sort_by(|a, b| a.id.cmp(&b.id));
            dump
        };
        let ordered = |reader: &mut FileDb| {
            let mut data = reader.rows(table).unwrap();
            data.sort_by_key(|row| match &row[1] {
                Cell::Number(n) => n.parse::<u64>().unwrap(),
                other => panic!("unexpected ordinal {other:?}"),
            });
            data
        };
        let before = ordered(&mut reader);
        assert_eq!(before.len(), 3);
        reader.verify_table_indexes(table).unwrap();
        let cache = |reader: &mut FileDb| {
            let rows = reader.config_rows("PARAMS").unwrap();
            [rows::REGISTRY, rows::XDTO, DB_NAMES, DB_NAMES_VERSION].map(|name| {
                let part = rows
                    .iter()
                    .find(|r| r.file_name.eq_ignore_ascii_case(name))
                    .unwrap();
                if matches!(name, rows::REGISTRY | rows::XDTO) {
                    inflate_complete_row(&part.binary).unwrap()
                } else {
                    part.binary.clone()
                }
            })
        };
        let old_cache = cache(&mut reader);
        let old_unrelated = unrelated(&mut reader);
        drop(reader);
        ok(&import(&edited));
        // One clean-room generated row with a valid physical layout but a
        // different ordinal must reject publication before replacing either
        // the database or the recovery file.
        let mut stale = before.clone();
        stale[0][1] = Cell::Number("10".into());
        let replace = |data: &[ibcmd_filedb::Row]| {
            ibcmd_filedb::open_for_write(&db)
                .unwrap()
                .mutate(&[Mutation::Rows { table, rows: data }])
                .unwrap();
        };
        replace(&stale);
        let rejected_file = fs::read(db.join("1Cv8.1CD")).unwrap();
        let rejected_backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        let rejected = apply();
        assert!(!rejected.status.success());
        assert!(
            String::from_utf8_lossy(&rejected.stderr).contains("complete active preimage"),
            "{}",
            String::from_utf8_lossy(&rejected.stderr)
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), rejected_file);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            rejected_backup
        );
        replace(&before);
        let staged_image = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        let recovery_file = ibcmd_filedb::backup_file(&db);
        assert_eq!(fs::read(&recovery_file).unwrap(), staged_image);
        // Restore the exact transactional backup into a separate disposable
        // File database and replay its retained stage using our own CLI.
        let recovery_dir = scratch("enum-order-recovery");
        let restored = recovery_dir.join("restored-db");
        fs::create_dir(&restored).unwrap();
        fs::copy(&recovery_file, restored.join("1Cv8.1CD")).unwrap();
        let mut restored_reader = FileDb::open(&restored).unwrap();
        assert_eq!(ordered(&mut restored_reader), before);
        assert_eq!(cache(&mut restored_reader), old_cache);
        assert_eq!(unrelated(&mut restored_reader), old_unrelated);
        assert!(
            !restored_reader
                .config_rows("CONFIGSAVE")
                .unwrap()
                .is_empty()
        );
        drop(restored_reader);
        let mut restore_data = std::ffi::OsString::from("--data=");
        restore_data.push(recovery_dir.join("restored-data"));
        let run_restored = |mut args: Vec<std::ffi::OsString>| {
            args.extend([db_path(&restored), platform.clone(), restore_data.clone()]);
            run_without_platform(&args)
        };
        ok(&run_restored(vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            "--dynamic=disable".into(),
            "--force".into(),
        ]));
        let restored_export = recovery_dir.join("restored-export");
        ok(&run_restored(vec![
            "infobase".into(),
            "config".into(),
            "export".into(),
            restored_export.as_os_str().into(),
        ]));
        let mut recovered_tree = files(&restored_export);
        recovered_tree.remove("ConfigDumpInfo.xml");
        assert_eq!(recovered_tree, expected);
        assert_eq!(identities(&restored_export), identities(&baseline));
        let recovered_scratch = recovery_dir.0.clone();
        drop(recovery_dir);
        assert!(
            !recovered_scratch.exists(),
            "{profile}: recovery scratch cleanup failed"
        );
        let after = dir.join("reordered");
        ok(&export(&after));
        let mut actual = files(&after);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, expected);
        assert_eq!(identities(&after), identities(&baseline));
        let mut reader = FileDb::open(&db).unwrap();
        let changed = ordered(&mut reader);
        for (index, old_index) in [1_usize, 2, 0].into_iter().enumerate() {
            assert_eq!(changed[index][0], before[old_index][0]);
            assert_eq!(changed[index][1], before[index][1]);
        }
        reader.verify_table_indexes(table).unwrap();
        let next_cache = cache(&mut reader);
        assert_ne!(next_cache[0], old_cache[0]);
        assert_ne!(next_cache[1], old_cache[1]);
        assert_eq!(next_cache[2..], old_cache[2..]);
        assert_eq!(unrelated(&mut reader), old_unrelated);
        drop(reader);
        ok(&import(&baseline));
        ok(&apply());
        let inverse = dir.join("inverse");
        ok(&export(&inverse));
        let mut actual = files(&inverse);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, initial);
        assert_eq!(identities(&inverse), identities(&baseline));
        let mut reader = FileDb::open(&db).unwrap();
        assert_eq!(ordered(&mut reader), before);
        assert_eq!(cache(&mut reader), old_cache);
        assert_eq!(unrelated(&mut reader), old_unrelated);
        reader.verify_table_indexes(table).unwrap();
        drop(reader);
        let before_repeat = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before_repeat);

        let added_id = uuid::Uuid::from_u128(0xee4);
        let added = xml[ranges[0].clone()]
            .replace(
                &uuid::Uuid::from_u128(0xee3).to_string(),
                &added_id.to_string(),
            )
            .replace("Третий", "Четвертый");
        let addition = format!(
            "{}{}{gap}{added}{gap}{}{gap}{}{}",
            &xml[..positions[0]],
            &xml[ranges[1].clone()],
            &xml[ranges[2].clone()],
            &xml[ranges[0].clone()],
            &xml[end..]
        );
        let added_source = dir.join("added-source");
        let mut added_expected = initial.clone();
        added_expected.insert(ENUM.into(), addition.into_bytes());
        for (name, bytes) in &added_expected {
            write(&added_source, name, bytes);
        }
        ok(&import(&added_source));
        replace(&stale);
        let rejected_file = fs::read(db.join("1Cv8.1CD")).unwrap();
        let rejected_backup = fs::read(&recovery_file).unwrap();
        let rejected = apply();
        assert!(!rejected.status.success());
        assert!(
            String::from_utf8_lossy(&rejected.stderr).contains("complete active preimage"),
            "{}",
            String::from_utf8_lossy(&rejected.stderr)
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), rejected_file);
        assert_eq!(fs::read(&recovery_file).unwrap(), rejected_backup);
        replace(&before);
        let addition_stage = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(&recovery_file).unwrap(), addition_stage);

        let addition_export = dir.join("added-export");
        ok(&export(&addition_export));
        let mut actual = files(&addition_export);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, added_expected);
        let mut expected_manifest = identities(&baseline);
        let owner = expected_manifest
            .entries
            .iter_mut()
            .find(|entry| entry.name == "Enum.CovTemplate")
            .unwrap();
        owner.children.push(ibcmd_xml::config_dump_info::Part {
            name: "Enum.CovTemplate.EnumValue.Четвертый".into(),
            id: added_id.to_string(),
        });
        owner.children.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(identities(&addition_export), expected_manifest);

        let mut reader = FileDb::open(&db).unwrap();
        let added_reference =
            ibcmd_restructure::initial::reference_storage_bytes(added_id.as_bytes());
        let expected_rows = [
            before[1][0].clone(),
            Cell::Binary(added_reference.to_vec()),
            before[2][0].clone(),
            before[0][0].clone(),
        ]
        .into_iter()
        .enumerate()
        .map(|(at, reference)| vec![reference, Cell::Number(at.to_string())])
        .collect::<Vec<_>>();
        assert_eq!(ordered(&mut reader), expected_rows);
        reader.verify_table_indexes(table).unwrap();
        assert_eq!(unrelated(&mut reader), old_unrelated);
        let next_cache = cache(&mut reader);
        assert_ne!(next_cache[0], old_cache[0]);
        assert_ne!(next_cache[1], old_cache[1]);
        assert_eq!(next_cache[2..], old_cache[2..]);
        drop(reader);

        let addition_recovery = scratch("enum-value-addition-recovery");
        let recovered = addition_recovery.join("db");
        fs::create_dir(&recovered).unwrap();
        fs::copy(&recovery_file, recovered.join("1Cv8.1CD")).unwrap();
        let mut recovered_reader = FileDb::open(&recovered).unwrap();
        assert_eq!(ordered(&mut recovered_reader), before);
        assert_eq!(cache(&mut recovered_reader), old_cache);
        assert_eq!(unrelated(&mut recovered_reader), old_unrelated);
        assert!(
            !recovered_reader
                .config_rows("CONFIGSAVE")
                .unwrap()
                .is_empty()
        );
        drop(recovered_reader);
        let mut recovery_data = std::ffi::OsString::from("--data=");
        recovery_data.push(addition_recovery.join("data"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "apply".into(),
            "--dynamic=disable".into(),
            "--force".into(),
            db_path(&recovered),
            platform.clone(),
            recovery_data,
        ]));
        let mut recovered_reader = FileDb::open(&recovered).unwrap();
        assert_eq!(ordered(&mut recovered_reader), expected_rows);
        assert_eq!(cache(&mut recovered_reader), next_cache);
        drop(recovered_reader);
        let recovered_scratch = addition_recovery.0.clone();
        drop(addition_recovery);
        assert!(!recovered_scratch.exists());
        let added_image = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), added_image);

        ok(&import(&baseline));
        let reduction_stage = fs::read(db.join("1Cv8.1CD")).unwrap();
        let retained_backup = fs::read(&recovery_file).unwrap();
        let rejected = apply();
        assert!(!rejected.status.success());
        assert!(
            String::from_utf8_lossy(&rejected.stderr)
                .contains("File Enum removal also reorders retained values"),
            "{}",
            String::from_utf8_lossy(&rejected.stderr)
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), reduction_stage);
        assert_eq!(fs::read(&recovery_file).unwrap(), retained_backup);
        let own = dir.0.clone();
        drop(dir);
        assert!(!own.exists(), "{profile}: enum case cleanup failed");
    }
}

#[test]
#[ignore = "requires the sealed standalone scheduled-job fixture pair on both target builds"]
fn own_file_first_predefined_job_matches_the_archived_seed_on_both_profiles() {
    use ibcmd_filedb::Cell;
    use ibcmd_module_blob::v8_container::parse_v8_container;
    use sha2::{Digest, Sha256};

    let oracle = PathBuf::from(
        std::env::var_os("IBCMD_TEST_FIRST_SCHEDULED_JOB_ORACLES")
            .expect("explicit oracle directory"),
    );
    let manifest = serde_json::from_slice::<serde_json::Value>(
        &fs::read(oracle.join("manifest.json")).unwrap(),
    )
    .unwrap();
    let hash = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    for profile in ["8.3.27.2214", "8.5.1.1529"] {
        let expected = manifest["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["profile"] == profile && entry["mode"] == "predefined")
            .unwrap();
        let held = oracle.join(profile).join("predefined");
        let original = fs::read(held.join("staged.1CD")).unwrap();
        assert_eq!(hash(&original), expected["staged_sha256"].as_str().unwrap());
        let archived_rows = fs::read(held.join("applied-rows.json")).unwrap();
        assert_eq!(
            hash(&archived_rows),
            expected["readback_sha256"].as_str().unwrap()
        );
        let archived = serde_json::from_slice::<serde_json::Value>(&archived_rows).unwrap();
        let table_name = "_ScheduledJobs53";
        let archived_table = archived["tables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|table| table["name"] == table_name)
            .unwrap();
        let expected_row = archived_table["data"]["rows"][0].as_array().unwrap();

        let own = scratch("first-scheduled-job");
        let image = own.join("1Cv8.1CD");
        fs::write(&image, &original).unwrap();
        let args = [
            "infobase".into(),
            "config".into(),
            "apply".into(),
            db_path(&own),
            format!("--platform={profile}").into(),
            "--dynamic=disable".into(),
            "--force".into(),
        ];
        ok(&run_without_platform(&args));
        let applied_bytes = fs::read(&image).unwrap();
        let backup = ibcmd_filedb::backup_file(&own);
        assert_eq!(fs::read(&backup).unwrap(), original);
        {
            let mut stored = ibcmd_filedb::FileDb::open(&image).unwrap();
            assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
            let table = stored.table(table_name).unwrap();
            let actual_fields = table
                .fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>();
            let expected_fields = archived_table["field_names"]
                .as_array()
                .unwrap()
                .iter()
                .map(|field| field.as_str().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(actual_fields, expected_fields);
            let rows = stored.rows(table_name).unwrap();
            let [row] = rows.as_slice() else {
                panic!("expected one predefined job");
            };
            let Cell::Binary(identity) = &row[0] else {
                panic!("expected publication-bound job identity");
            };
            assert_eq!(identity.len(), 16);
            assert!(identity.iter().any(|byte| *byte != 0));
            for (column, (value, archived)) in row.iter().zip(expected_row).enumerate().skip(1) {
                match value {
                    Cell::Binary(bytes) if expected_fields[column] == "_ACTIVATIONCONDITION" => {
                        let elements = parse_v8_container(bytes).unwrap();
                        let [stream] = elements.as_slice() else {
                            panic!("expected exactly one activation stream");
                        };
                        assert_eq!(stream.name, "$Stream$");
                        assert_eq!(
                            hash(&stream.data),
                            "4e603da63b7bd1e8c82abf986f4e9cd673e9d1aa6a9de4083a249591d40beca5"
                        );
                    }
                    Cell::Binary(bytes) => {
                        assert_eq!(hex(bytes), archived["hex"].as_str().unwrap())
                    }
                    Cell::String(text) | Cell::Number(text) => {
                        assert_eq!(text, archived["value"].as_str().unwrap())
                    }
                    Cell::Bool(value) => assert_eq!(*value, archived["value"].as_bool().unwrap()),
                    Cell::DateTime(value) => {
                        assert_eq!(hex(&value.0), archived["hex"].as_str().unwrap())
                    }
                    value => panic!(
                        "unexpected job field {}: {value:?}",
                        expected_fields[column]
                    ),
                }
            }
            assert_eq!(stored.verify_table_indexes(table_name).unwrap(), 1);
        }
        ok(&run_without_platform(&args));
        assert_eq!(fs::read(&image).unwrap(), applied_bytes);
        assert_eq!(fs::read(&backup).unwrap(), original);
        assert_eq!(fs::read(held.join("staged.1CD")).unwrap(), original);
    }
}

#[test]
#[ignore = "requires the sealed ordinary scheduled-job fixture pair on both target builds"]
fn own_file_first_ordinary_job_allocates_an_empty_table_on_both_profiles() {
    use sha2::{Digest, Sha256};

    let oracle = PathBuf::from(
        std::env::var_os("IBCMD_TEST_FIRST_ORDINARY_JOB_ORACLES")
            .expect("explicit oracle directory"),
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(oracle.join("manifest.json")).unwrap()).unwrap();
    for profile in ["8.3.27.2214", "8.5.1.1529"] {
        let witness = manifest["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["profile"] == profile && entry["mode"] == "ordinary")
            .unwrap();
        let original = fs::read(oracle.join(profile).join("ordinary/staged.1CD")).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&original)),
            witness["staged_sha256"].as_str().unwrap()
        );
        let own = scratch("first-ordinary-job");
        let image = own.join("1Cv8.1CD");
        fs::write(&image, &original).unwrap();
        let args = [
            "infobase".into(),
            "config".into(),
            "apply".into(),
            db_path(&own),
            format!("--platform={profile}").into(),
            "--dynamic=disable".into(),
            "--force".into(),
        ];
        ok(&run_without_platform(&args));
        let applied = fs::read(&image).unwrap();
        let mut stored = ibcmd_filedb::FileDb::open(&image).unwrap();
        assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert!(stored.rows("_ScheduledJobs53").unwrap().is_empty());
        assert_eq!(stored.verify_table_indexes("_ScheduledJobs53").unwrap(), 0);
        drop(stored);
        ok(&run_without_platform(&args));
        assert_eq!(fs::read(&image).unwrap(), applied);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&own)).unwrap(), original);
    }
}

#[test]
fn own_file_first_enum_seeds_exact_descriptor_order_on_both_profiles() {
    use ibcmd_filedb::{
        Cell, Field, FieldKind, IndexDefinition, IndexField, Mutation, TableDefinition,
    };
    use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
    use uuid::Uuid;

    let owner_ids = [Uuid::from_u128(0xa000), Uuid::from_u128(0xa001)];
    let value_ids = [
        "00112233-4455-4677-8899-aabbccddeeff",
        "fedcba98-7654-4321-9234-56789abcdef0",
        "11223344-5566-4788-99aa-bbccddeeff00",
    ];
    // Independently measured reference octet order, not a call to the seed
    // encoder under test. Sequence is deliberately not UUID sort order.
    let expected = vec![
        vec![
            Cell::Binary(vec![
                0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x46, 0x77, 0x44, 0x55, 0x00, 0x11,
                0x22, 0x33,
            ]),
            Cell::Number("0".into()),
        ],
        vec![
            Cell::Binary(vec![
                0x92, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x43, 0x21, 0x76, 0x54, 0xfe, 0xdc,
                0xba, 0x98,
            ]),
            Cell::Number("1".into()),
        ],
        vec![
            Cell::Binary(vec![
                0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x00, 0x47, 0x88, 0x55, 0x66, 0x11, 0x22,
                0x33, 0x44,
            ]),
            Cell::Number("2".into()),
        ],
    ];
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("enum-first");
        let source = ordinary_first_source(&dir, modern);
        let root = source.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap().replace(
            "</ChildObjects>",
            "<Enum>GeneratedEmpty</Enum><Enum>GeneratedValues</Enum></ChildObjects>",
        );
        fs::write(root, xml).unwrap();
        let corpus = if modern {
            "8.5.1.1529/combined"
        } else {
            "8.3.27.2342/enums"
        };
        let template = fs::read_to_string(fixtures().join(format!(
            "../1c-fixtures/coverage/{corpus}/native/Enums/CovTemplate.xml"
        )))
        .unwrap();
        let document = MetadataXml::parse(template.as_bytes()).unwrap();
        let original = document.object().unwrap().attr("uuid").unwrap();
        fs::create_dir(source.join("Enums")).unwrap();
        for (index, name) in ["GeneratedEmpty", "GeneratedValues"].iter().enumerate() {
            let mut xml = template
                .replace(original, &owner_ids[index].to_string())
                .replace("CovTemplate", name);
            for (offset, node) in document
                .object()
                .unwrap()
                .child("InternalInfo")
                .unwrap()
                .children
                .iter()
                .flat_map(|generated| &generated.children)
                .enumerate()
            {
                xml = xml.replace(
                    &node.text,
                    &Uuid::from_u128(0xb000 + index as u128 * 0x100 + offset as u128).to_string(),
                );
            }
            if index == 1 {
                let values = ["Третий", "Первый", "Второй"].iter().zip(value_ids).map(|(name, id)| format!(
                    "<EnumValue uuid=\"{id}\"><Properties><Name>{name}</Name><Synonym/><Comment/>{}</Properties></EnumValue>",
                    if modern { "<Color>pal:Red</Color>" } else { "" }
                )).collect::<String>();
                xml = xml.replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>{values}</ChildObjects>"),
                );
            }
            fs::write(source.join(format!("Enums/{name}.xml")), xml).unwrap();
        }
        let db = dir.join("base");
        let dbarg = db_path(&db);
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let create = |path: &Path| {
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                db_path(path),
                platform_arg.clone(),
                "--locale=en_US".into(),
                "--create-database".into(),
            ]))
        };
        create(&db);
        let control = vec![vec![Cell::Binary(vec![0x17; 16])]];
        let definition = TableDefinition {
            name: "ENUMCONTROL".into(),
            fields: vec![Field {
                name: "ID".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![IndexDefinition {
                name: "CONTROLKEY".into(),
                unique: true,
                fields: vec![IndexField {
                    name: "ID".into(),
                    length: 16,
                }],
            }],
        };
        ibcmd_filedb::open_for_write(&db)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &control,
            }])
            .unwrap();
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg.clone(),
            platform_arg.clone(),
            source.into_os_string(),
        ]));
        let export = |path: &Path, output: &Path| {
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(path),
                platform_arg.clone(),
                output.as_os_str().to_owned(),
            ]))
        };
        let staged = dir.join("staged");
        export(&db, &staged);
        let verify = |path: &Path| {
            let mut stored = ibcmd_filedb::FileDb::open(path).unwrap();
            assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
            let params = stored.config_rows("PARAMS").unwrap();
            let names = ibcmd_restructure::names::DbNames::parse_row(
                &params
                    .iter()
                    .find(|r| r.file_name == "DBNames")
                    .unwrap()
                    .binary,
            )
            .unwrap();
            assert_eq!(
                params
                    .iter()
                    .filter(|row| row.file_name.ends_with(".si"))
                    .count(),
                16
            );
            for (i, id) in owner_ids.iter().enumerate() {
                let number = names.number_of(&id.to_string(), "Enum").unwrap();
                assert_eq!(number, 55 + i as u64, "root allocation order");
                let name = stored
                    .tables()
                    .find(|table| table.name.eq_ignore_ascii_case(&format!("_Enum{number}")))
                    .unwrap()
                    .name
                    .clone();
                let table = stored.table(&name).unwrap();
                assert_eq!(
                    table
                        .fields
                        .iter()
                        .map(|f| (f.name.as_str(), f.kind, f.length, f.precision, f.nullable))
                        .collect::<Vec<_>>(),
                    [
                        ("_IDRREF", FieldKind::Binary, 16, 0, false),
                        ("_ENUMORDER", FieldKind::Numeric, 10, 0, false),
                    ]
                );
                assert_eq!(
                    table
                        .indexes
                        .iter()
                        .map(|idx| (
                            idx.unique,
                            idx.fields
                                .iter()
                                .map(|f| (f.name.as_str(), f.length))
                                .collect::<Vec<_>>()
                        ))
                        .collect::<Vec<_>>(),
                    [
                        (true, vec![("_IDRREF", 16)]),
                        (true, vec![("_ENUMORDER", 0), ("_IDRREF", 16)]),
                    ]
                );
                let rows = stored.rows(&name).unwrap();
                if i == 0 {
                    assert!(rows.is_empty());
                } else {
                    assert_eq!(rows, expected);
                }
                assert_eq!(stored.verify_table_indexes(&name).unwrap(), 2 * rows.len());
            }
            params
        };
        let apply = |path: &Path| {
            let args = [
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(path),
                platform_arg.clone(),
                "--dynamic=disable".into(),
            ];
            let before = fs::read(path.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(ibcmd_filedb::backup_file(path)).unwrap(), before);
            let params = verify(path);
            let published = fs::read(path.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(path.join("1Cv8.1CD")).unwrap(), published);
            assert_eq!(fs::read(ibcmd_filedb::backup_file(path)).unwrap(), before);
            params
        };
        let params = apply(&db);
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert_eq!(stored.rows("ENUMCONTROL").unwrap(), control);
        assert_eq!(stored.verify_table_indexes("ENUMCONTROL").unwrap(), 1);
        drop(stored);
        let active = dir.join("active");
        export(&db, &active);
        assert_same_tree(&staged, &active, &["ConfigDumpInfo.xml"]);
        let cf = dir.join("enum.cf");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "save".into(),
            dbarg,
            platform_arg.clone(),
            "--db".into(),
            cf.clone().into_os_string(),
        ]));
        let cfdb = dir.join("cf-base");
        create(&cfdb);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "load".into(),
            db_path(&cfdb),
            platform_arg.clone(),
            cf.into_os_string(),
        ]));
        let cf_params = apply(&cfdb);
        for row in params
            .iter()
            .filter(|r| r.file_name.ends_with(".si") || r.file_name == "DBNames")
        {
            let copied = cf_params
                .iter()
                .find(|r| r.file_name == row.file_name)
                .unwrap();
            assert_eq!(
                ibcmd_restructure::names::inflate(&row.binary).unwrap(),
                ibcmd_restructure::names::inflate(&copied.binary).unwrap(),
                "{}",
                row.file_name
            );
        }
        let cf_export = dir.join("cf-export");
        export(&cfdb, &cf_export);
        assert_same_tree(&active, &cf_export, &["ConfigDumpInfo.xml"]);
    }
}

#[test]
fn existing_catalog_attribute_edits_stage_only_the_selected_type() {
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("catalog-attribute-type");
        let source = ordinary_first_source(&dir, modern);
        let path = "Catalogs/CovTemplate.xml";
        let catalog = fs::read_to_string(source.join(path)).unwrap();
        let attributes = ["Sibling", "DemoField"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                owner_members::attribute_xml(
                    &uuid::Uuid::from_u128(5400 + i as u128).to_string(),
                    name,
                    true,
                )
                .replace(">12</v8:Length>", ">20</v8:Length>")
            })
            .collect::<String>();
        fs::write(
            source.join(path),
            owner_members::append_children(&catalog, &attributes),
        )
        .unwrap();
        let base = dir.join("base");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let command = |op: &str, db: &Path, tree: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                op.into(),
                db_path(db),
                platform_arg.clone(),
            ];
            if let Some(tree) = tree {
                args.push(tree.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        ok(&command("import", &base, Some(&source)));
        ok(&command("apply", &base, None));
        let active = |path: &Path| {
            ibcmd_filedb::FileDb::open(path)
                .unwrap()
                .config_rows("CONFIG")
                .unwrap()
        };
        let original = active(&base);
        for edit in ["length", "boolean", "number", "unsupported"] {
            let db = dir.join(edit);
            fs::create_dir(&db).unwrap();
            let database = db.join("1Cv8.1CD");
            fs::copy(base.join("1Cv8.1CD"), &database).unwrap();
            let input = db.join("edited");
            ok(&command("export", &db, Some(&input)));
            let xml = fs::read_to_string(input.join(path)).unwrap();
            let (before, tail) = xml.split_once("<Name>DemoField</Name>").unwrap();
            let mut changed = tail.replacen(">20</v8:Length>", ">50</v8:Length>", 1);
            if matches!(edit, "boolean" | "number") {
                let start = tail.find("<v8:Type>xs:string").unwrap();
                let end =
                    tail.find("</v8:StringQualifiers>").unwrap() + "</v8:StringQualifiers>".len();
                let (ty, fill) = if edit == "boolean" {
                    (
                        "<v8:Type>xs:boolean</v8:Type>",
                        r#"<FillValue xsi:type="xs:boolean">false</FillValue>"#,
                    )
                } else {
                    (
                        concat!(
                            "<v8:Type>xs:decimal</v8:Type>\r\n",
                            "\t\t\t\t\t\t<v8:NumberQualifiers>\r\n",
                            "\t\t\t\t\t\t\t<v8:Digits>10</v8:Digits>\r\n",
                            "\t\t\t\t\t\t\t<v8:FractionDigits>2</v8:FractionDigits>\r\n",
                            "\t\t\t\t\t\t\t<v8:AllowedSign>Any</v8:AllowedSign>\r\n",
                            "\t\t\t\t\t\t</v8:NumberQualifiers>"
                        ),
                        r#"<FillValue xsi:type="xs:decimal">0</FillValue>"#,
                    )
                };
                changed = tail.replace(r#"<FillValue xsi:type="xs:string"/>"#, fill);
                changed.replace_range(start..end, ty);
            } else if edit == "unsupported" {
                changed = changed.replacen("</Properties>", "<UnknownField/></Properties>", 1);
            }
            assert_ne!(changed, tail);
            fs::write(
                input.join(path),
                format!("{before}<Name>DemoField</Name>{changed}"),
            )
            .unwrap();
            let backup = ibcmd_filedb::backup_file(&db);
            fs::write(&backup, b"earlier backup").unwrap();
            let result = command("import", &db, Some(&input));
            if edit == "unsupported" {
                assert!(!result.status.success());
                assert_eq!(
                    fs::read(&database).unwrap(),
                    fs::read(base.join("1Cv8.1CD")).unwrap()
                );
                assert_eq!(fs::read(&backup).unwrap(), b"earlier backup");
                continue;
            }
            ok(&result);
            assert_eq!(active(&db), original);
            let output = db.join("output");
            ok(&command("export", &db, Some(&output)));
            assert_same_tree(&input, &output, &["ConfigDumpInfo.xml"]);
        }
    }
}

#[test]
fn own_file_first_apply_declared_catalog_document_members_on_both_profiles() {
    use ibcmd_filedb::{
        Cell, Field, FieldKind, IndexDefinition, IndexField, Mutation, TableDefinition,
    };
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("owner-member-first");
        let source = ordinary_first_source(&dir, modern);
        for (kind, base, digits) in [("Catalogs", 1000u128, 9u32), ("Documents", 2000u128, 7u32)] {
            let path = source.join(kind).join("CovTemplate.xml");
            let xml = fs::read_to_string(&path).unwrap();
            let mut children = owner_members::attribute_xml(
                &uuid::Uuid::from_u128(base + 1).to_string(),
                "OwnText",
                kind == "Catalogs",
            );
            children.push_str(&owner_members::builtin_attributes(
                base * 100,
                kind == "Catalogs",
            ));
            children.push_str(&owner_members::section_xml(
                kind,
                "CovTemplate",
                base * 10,
                digits,
                true,
            ));
            fs::write(path, owner_members::append_children(&xml, &children)).unwrap();
        }
        let db = dir.join("base");
        let dbarg = db_path(&db);
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let definition = TableDefinition {
            name: "APPLYCONTROL".into(),
            fields: vec![Field {
                name: "ID".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![IndexDefinition {
                name: "CONTROLKEY".into(),
                unique: true,
                fields: vec![IndexField {
                    name: "ID".into(),
                    length: 16,
                }],
            }],
        };
        let control = vec![vec![Cell::Binary(vec![17; 16])]];
        ibcmd_filedb::open_for_write(&db)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &control,
            }])
            .unwrap();
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg.clone(),
            platform_arg.clone(),
            source.clone().into_os_string(),
        ]));
        let staged_export = dir.join("staged");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            dbarg.clone(),
            platform_arg.clone(),
            staged_export.clone().into_os_string(),
        ]));
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let report_file = dir.join("apply.json");
        let mut reportarg = std::ffi::OsString::from("--report=");
        reportarg.push(&report_file);
        let args = vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--dynamic=disable".into(),
            reportarg,
        ];
        ok(&run_without_platform(&args));
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(&report_file).unwrap()).unwrap();
        assert_eq!(report["created_tables"], 4);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
        let params = stored.config_rows("PARAMS").unwrap();
        assert_eq!(
            params
                .iter()
                .filter(|row| row.file_name.ends_with(".si"))
                .count(),
            16
        );
        let names = ibcmd_restructure::names::DbNames::parse_row(
            &params
                .iter()
                .find(|r| r.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        for (base, digits) in [(1000u128, 9u32), (2000u128, 7u32)] {
            let own = names
                .number_of(&uuid::Uuid::from_u128(base + 1).to_string(), "Fld")
                .unwrap();
            let section_id = uuid::Uuid::from_u128(base * 10).to_string();
            let vt = names.number_of(&section_id, "VT").unwrap();
            let line = names.number_of(&section_id, "LineNo").unwrap();
            let attr = names
                .number_of(&uuid::Uuid::from_u128(base * 10 + 5).to_string(), "Fld")
                .unwrap();
            assert!(stored.tables().any(|t| {
                t.fields
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(&format!("_Fld{own}")))
            }));
            let table = stored
                .tables()
                .find(|t| t.name.to_lowercase().ends_with(&format!("_vt{vt}")))
                .unwrap();
            assert!(
                table
                    .fields
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(&format!("_Fld{attr}")))
            );
            let field = table
                .fields
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(&format!("_LineNo{line}")))
                .unwrap();
            assert_eq!(
                (field.kind, field.length, field.precision),
                (FieldKind::Numeric, digits, 0)
            );
        }
        let new_tables = stored
            .tables()
            .filter(|t| t.name.starts_with("_Reference") || t.name.starts_with("_Document"))
            .map(|t| t.name.clone())
            .collect::<Vec<_>>();
        assert_eq!(new_tables.len(), 4);
        for table in new_tables {
            assert!(stored.rows(&table).unwrap().is_empty());
            assert_eq!(stored.verify_table_indexes(&table).unwrap(), 0);
        }
        assert_eq!(stored.rows("APPLYCONTROL").unwrap(), control);
        assert_eq!(stored.verify_table_indexes("APPLYCONTROL").unwrap(), 1);
        drop(stored);
        let active = dir.join("active");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            dbarg.clone(),
            platform_arg.clone(),
            active.clone().into_os_string(),
        ]));
        assert_same_tree(&staged_export, &active, &["ConfigDumpInfo.xml"]);
        let published = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&run_without_platform(&args));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), published);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);

        // The same publication consumes ordinary CF prepared and loaded by
        // ibcmd-rs; neither source route depends on a platform executable.
        let cf = dir.join("members.cf");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "save".into(),
            dbarg,
            platform_arg.clone(),
            "--db".into(),
            cf.clone().into_os_string(),
        ]));
        let from_cf = dir.join("cf-base");
        let cfarg = db_path(&from_cf);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            cfarg.clone(),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "load".into(),
            cfarg.clone(),
            platform_arg.clone(),
            cf.into_os_string(),
        ]));
        let cf_before = fs::read(from_cf.join("1Cv8.1CD")).unwrap();
        let apply_args = vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            cfarg.clone(),
            platform_arg.clone(),
            "--dynamic=disable".into(),
        ];
        ok(&run_without_platform(&apply_args));
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&from_cf)).unwrap(),
            cf_before
        );
        let mut cf_db = ibcmd_filedb::FileDb::open(&from_cf).unwrap();
        assert!(cf_db.config_rows("CONFIGSAVE").unwrap().is_empty());
        let cf_params = cf_db.config_rows("PARAMS").unwrap();
        let cf_names = ibcmd_restructure::names::DbNames::parse_row(
            &cf_params
                .iter()
                .find(|r| r.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        assert_eq!(names, cf_names);
        for row in params.iter().filter(|r| r.file_name.ends_with(".si")) {
            let rhs = cf_params
                .iter()
                .find(|r| r.file_name == row.file_name)
                .unwrap();
            assert_eq!(
                ibcmd_restructure::names::inflate(&row.binary).unwrap(),
                ibcmd_restructure::names::inflate(&rhs.binary).unwrap(),
                "cache {}",
                row.file_name
            );
        }
        drop(cf_db);
        let cf_export = dir.join("cf-export");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            cfarg,
            platform_arg,
            cf_export.clone().into_os_string(),
        ]));
        assert_same_tree(&active, &cf_export, &["ConfigDumpInfo.xml"]);
        let cf_published = fs::read(from_cf.join("1Cv8.1CD")).unwrap();
        ok(&run_without_platform(&apply_args));
        assert_eq!(fs::read(from_cf.join("1Cv8.1CD")).unwrap(), cf_published);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&from_cf)).unwrap(),
            cf_before
        );
    }
}

#[test]
fn repair_resumes_measured_empty_first_file_generation_on_both_profiles() {
    use ibcmd_config_apply::snapshot::file as snapshot;
    use ibcmd_filedb::{Cell, FieldKind, Mutation, TableDefinition, Timestamp, open_for_write};
    use ibcmd_restructure::schema::{DbSchema, TableView, physical_tables};
    use ibcmd_restructure::service_cache::MOBILE_VERSIONS;
    use ibcmd_restructure_engine::restructure::storage;

    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("first-repair");
        let source = ordinary_first_source(&dir, modern);
        let base = dir.join("base.1CD");
        let donor = dir.join("donor.1CD");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            db_path(&base),
            platform_arg.clone(),
            source.clone().into_os_string(),
        ]));
        let mut session = open_for_write(&base).unwrap();
        let staged = session.config_rows("CONFIGSAVE").unwrap();
        let mut params = session.config_rows("PARAMS").unwrap();
        let mut files = session.config_rows("FILES").unwrap();
        let mut retained = staged[0].clone();
        retained.file_name = "retained-param-fixture".into();
        retained.attributes = 7;
        params.push(retained.clone());
        retained.file_name = "retained-file-fixture".into();
        files.push(retained);
        session
            .mutate(&[
                Mutation::Config {
                    table: "PARAMS",
                    rows: &params,
                },
                Mutation::Config {
                    table: "FILES",
                    rows: &files,
                },
            ])
            .unwrap();
        let mut session = open_for_write(&base).unwrap();
        let prepared = snapshot::read(&mut session).unwrap().configuration;
        let params = session.config_rows("PARAMS").unwrap();
        let mut files = session.config_rows("FILES").unwrap();
        let old_schema_rows = session.rows("DBSCHEMA").unwrap();
        drop(session);
        fs::copy(&base, &donor).unwrap();
        let apply = |target: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(target),
                platform_arg.clone(),
                "--dynamic=disable".into(),
            ])
        };
        let repair = |mode: &[&str]| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                "repair".into(),
                db_path(&base),
                platform_arg.clone(),
            ];
            args.extend(mode.iter().map(std::ffi::OsString::from));
            run_without_platform(&args)
        };
        let assert_refused = |reason: &str| {
            let before = fs::read(&base).unwrap();
            let backup = fs::read(ibcmd_filedb::backup_file(&base)).unwrap();
            let result = repair(&[]);
            assert!(!result.status.success());
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(reason),
                "{result:?}"
            );
            assert_eq!(fs::read(&base).unwrap(), before);
            assert_eq!(fs::read(ibcmd_filedb::backup_file(&base)).unwrap(), backup);
        };
        // Native settled repair is not a graph check. Preserve even a missing
        // descriptor; refuse malformed protocol and dynamic/unknown markers.
        let root = staged.iter().find(|row| row.file_name == "root").unwrap();
        let owner = ibcmd_restructure::configuration_service::parse_root_plain(
            &ibcmd_restructure::configuration_service::inflate_complete_row(&root.binary).unwrap(),
        )
        .unwrap()
        .configuration_uuid;
        let missing = staged
            .iter()
            .filter(|row| row.file_name != owner)
            .cloned()
            .collect::<Vec<_>>();
        assert!(missing.len() < staged.len());
        ibcmd_filedb::replace_config_table(&base, "CONFIGSAVE", &missing).unwrap();
        let before = fs::read(&base).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&base)).unwrap();
        ok(&repair(&["--fix-metadata"]));
        assert_eq!(fs::read(&base).unwrap(), before);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&base)).unwrap(), backup);
        let mut malformed = staged.clone();
        let deleted = malformed
            .iter_mut()
            .find(|row| row.file_name == "deleted")
            .unwrap();
        deleted.binary = ibcmd_module_blob::deflate_raw(b"1").unwrap();
        deleted.data_size = deleted.binary.len() as u64;
        ibcmd_filedb::replace_config_table(&base, "CONFIGSAVE", &malformed).unwrap();
        assert_refused("deletion count differs");
        let mut dynamic = staged.clone();
        let mut marker = root.clone();
        marker.file_name = "DynamicallyUpdated".into();
        dynamic.push(marker);
        ibcmd_filedb::replace_config_table(&base, "CONFIGSAVE", &dynamic).unwrap();
        assert_refused("unclassified recovery marker");
        ibcmd_filedb::replace_config_table(&base, "CONFIGSAVE", &staged).unwrap();
        ok(&apply(&donor));
        let mut donor_session = open_for_write(&donor).unwrap();
        let donor_snapshot = snapshot::read(&mut donor_session).unwrap().configuration;
        let old = DbSchema::parse(&prepared.published_schema).unwrap();
        let intended = DbSchema::parse(&donor_snapshot.published_schema).unwrap();
        let pending = DbSchema::from_tables(
            intended
                .tables()
                .iter()
                .filter(|entry| {
                    old.position(TableView::new(entry).unwrap().name())
                        .is_none()
                })
                .cloned()
                .collect(),
        );
        assert!(!pending.is_empty());
        let mut definitions = Vec::new();
        for position in 0..pending.len() {
            for physical in physical_tables(&pending.view(position).unwrap()).unwrap() {
                let actual = donor_session
                    .tables()
                    .find(|table| table.name.eq_ignore_ascii_case(&physical.name))
                    .unwrap_or_else(|| panic!("missing donor relation {}", physical.name));
                definitions.push(TableDefinition {
                    name: format!("{}NG", actual.name.to_uppercase()),
                    fields: actual.fields.clone(),
                    indexes: actual.indexes.clone(),
                });
            }
        }
        let mut mobile = donor_session
            .config_rows("FILES")
            .unwrap()
            .into_iter()
            .find(|row| row.file_name == MOBILE_VERSIONS)
            .unwrap();
        mobile.file_name.push_str("NEW");
        files.push(mobile);
        drop(donor_session);
        let clones: Vec<_> = staged
            .iter()
            .map(|row| {
                let mut row = row.clone();
                row.file_name.push_str(".new");
                row
            })
            .collect();
        let session = open_for_write(&base).unwrap();
        session
            .mutate(&[
                Mutation::Config {
                    table: "CONFIG",
                    rows: &clones,
                },
                Mutation::Config {
                    table: "FILES",
                    rows: &files,
                },
            ])
            .unwrap();
        let mut bad_clones = clones.clone();
        bad_clones[0].attributes ^= 1;
        ibcmd_filedb::replace_config_table(&base, "CONFIG", &bad_clones).unwrap();
        assert_refused("prepublication physical copy differs");
        ibcmd_filedb::replace_config_table(&base, "CONFIG", &clones).unwrap();
        let mut bad_files = files.clone();
        let mobile = bad_files
            .iter_mut()
            .find(|row| row.file_name == format!("{MOBILE_VERSIONS}NEW"))
            .unwrap();
        mobile.creation = Timestamp([0xff; 7]);
        mobile.modified = mobile.creation;
        ibcmd_filedb::replace_config_table(&base, "FILES", &bad_files).unwrap();
        assert_refused("pending mobile clock");
        ibcmd_filedb::replace_config_table(&base, "FILES", &files).unwrap();
        let early = fs::read(&base).unwrap();
        let early_backup = fs::read(ibcmd_filedb::backup_file(&base)).unwrap();
        for mode in [
            &[][..],
            &["--commit"][..],
            &["--rollback"][..],
            &["--fix-metadata"][..],
            &["--commit", "--fix-metadata"][..],
            &["--rollback", "--fix-metadata"][..],
        ] {
            ok(&repair(mode));
            assert_eq!(fs::read(&base).unwrap(), early);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&base)).unwrap(),
                early_backup
            );
        }
        let mut session = open_for_write(&base).unwrap();
        let table = session.table("SCHEMASTORAGE").unwrap();
        let status = table
            .fields
            .iter()
            .position(|field| field.name == "STATUS")
            .unwrap();
        let created = table
            .fields
            .iter()
            .position(|field| field.name == "NEWGENCREATED")
            .unwrap();
        let mut schemas = session.rows("SCHEMASTORAGE").unwrap();
        assert_eq!(schemas.len(), 1);
        schemas[0][status] = Cell::Number(storage::STATUS_CREATED.to_string());
        schemas[0][created] = Cell::Binary(pending.to_text());
        let mut mutations = vec![Mutation::Rows {
            table: "SCHEMASTORAGE",
            rows: &schemas,
        }];
        mutations.extend(definitions.iter().map(|definition| Mutation::Define {
            definition,
            rows: &[],
        }));
        session.mutate(&mutations).unwrap();
        let interrupted = fs::read(&base).unwrap();
        // An extra NG relation is not licensed by its suffix alone.
        let mut extra = definitions[0].clone();
        extra.name = "_UNCLASSIFIEDNG".into();
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &extra,
                rows: &[],
            }])
            .unwrap();
        let bad = fs::read(&base).unwrap();
        let bad_backup = fs::read(ibcmd_filedb::backup_file(&base)).unwrap();
        assert!(!repair(&[]).status.success());
        assert_eq!(fs::read(&base).unwrap(), bad);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&base)).unwrap(),
            bad_backup
        );
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Drop { table: &extra.name }])
            .unwrap();
        let mut later = schemas.clone();
        later[0][status] = Cell::Number(storage::STATUS_LOADED.to_string());
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &later,
            }])
            .unwrap();
        assert_refused("unclassified recovery status");
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &schemas,
            }])
            .unwrap();
        let populated = definitions[0]
            .fields
            .iter()
            .map(|field| {
                if field.nullable {
                    return Cell::Null;
                }
                match field.kind {
                    FieldKind::Binary => Cell::Binary(vec![0; field.length as usize]),
                    FieldKind::Bool => Cell::Bool(false),
                    FieldKind::Numeric => Cell::Number("0".into()),
                    FieldKind::FixedString | FieldKind::VarString | FieldKind::Text => {
                        Cell::String("x".into())
                    }
                    FieldKind::RowVersion => Cell::RowVersion([1; 16]),
                    FieldKind::Image => Cell::Binary(vec![]),
                    FieldKind::DateTime => {
                        Cell::DateTime(Timestamp::new(2026, 1, 1, 0, 0, 0).unwrap())
                    }
                }
            })
            .collect::<Vec<_>>();
        let table = definitions[0].name.as_str();
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table,
                rows: &[populated],
            }])
            .unwrap();
        assert_refused("contains unrepresented initial/application rows");
        open_for_write(&base)
            .unwrap()
            .mutate(&[Mutation::Rows { table, rows: &[] }])
            .unwrap();
        let before_repair = fs::read(&base).unwrap();
        ok(&repair(&["--rollback"]));
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&base)).unwrap(),
            before_repair
        );
        let repaired = fs::read(&base).unwrap();
        assert_ne!(repaired, interrupted);
        let mut session = open_for_write(&base).unwrap();
        for definition in &definitions {
            assert!(session.table(&definition.name).is_none());
        }
        assert_eq!(session.config_rows("CONFIG").unwrap(), clones);
        assert_eq!(session.config_rows("CONFIGSAVE").unwrap(), staged);
        assert_eq!(session.config_rows("FILES").unwrap(), files);
        assert_eq!(session.config_rows("PARAMS").unwrap(), params);
        assert_eq!(session.rows("DBSCHEMA").unwrap(), old_schema_rows);
        let schema_rows = session.rows("SCHEMASTORAGE").unwrap();
        let mut expected_schema_rows = schemas.clone();
        expected_schema_rows[0][status] = Cell::Number(storage::STATUS_IDLE.to_string());
        expected_schema_rows[0][created] = Cell::Binary(storage::EMPTY_GENERATION.to_vec());
        assert_eq!(schema_rows, expected_schema_rows);
        assert_eq!(
            schema_rows[0][status],
            Cell::Number(storage::STATUS_IDLE.to_string())
        );
        assert_eq!(
            schema_rows[0][created],
            Cell::Binary(storage::EMPTY_GENERATION.to_vec())
        );
        drop(session);
        ok(&repair(&[]));
        assert_eq!(fs::read(&base).unwrap(), repaired);
        ok(&apply(&base));
        let mut session = open_for_write(&base).unwrap();
        let published = snapshot::read(&mut session).unwrap().configuration;
        assert!(published.staged.is_empty());
        assert!(
            published
                .active
                .iter()
                .all(|row| !row.name.ends_with(".new"))
        );
        assert!(published.files.iter().all(|row| !row.name.ends_with("NEW")));
        assert_eq!(published.published_schema, donor_snapshot.published_schema);
        let version = |state: &ibcmd_config_apply::snapshot::ConfigurationSnapshot| {
            state
                .active
                .iter()
                .filter(|row| row.name == "versions")
                .map(|row| {
                    (
                        row.name.clone(),
                        row.part,
                        row.bytes.clone(),
                        row.data_size,
                        row.attributes,
                    )
                })
                .collect::<Vec<_>>()
        };
        // Both candidates publish the exact original prepared generation;
        // their new active timestamps need not be equal.
        assert_eq!(version(&published), version(&donor_snapshot));
        drop(session);
        let first_export = dir.join("donor-export");
        let resumed_export = dir.join("resumed-export");
        for (path, output) in [(&donor, &first_export), (&base, &resumed_export)] {
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(path),
                platform_arg.clone(),
                output.clone().into_os_string(),
            ]));
        }
        assert_same_tree(&first_export, &resumed_export, &["ConfigDumpInfo.xml"]);
        let done = fs::read(&base).unwrap();
        ok(&repair(&[]));
        ok(&apply(&base));
        assert_eq!(fs::read(&base).unwrap(), done);
    }
}

#[test]
fn own_file_first_apply_publishes_ordinary_configuration_on_both_profiles() {
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("own-first-apply");
        let source = ordinary_first_source(&dir, modern);
        let db = dir.join("base");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let dbarg = db_path(&db);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let check_metadata = || {
            let file = db.join("1Cv8.1CD");
            let before = fs::read(&file).unwrap();
            let backup = ibcmd_filedb::backup_file(&db);
            let backup_before = fs::read(&backup).ok();
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "check".into(),
                dbarg.clone(),
                platform_arg.clone(),
            ]));
            assert_eq!(fs::read(file).unwrap(), before);
            assert_eq!(fs::read(backup).ok(), backup_before);
        };
        check_metadata();
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg.clone(),
            platform_arg.clone(),
            source.into_os_string(),
        ]));
        check_metadata();
        let staged_export = dir.join("staged");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            dbarg.clone(),
            platform_arg.clone(),
            staged_export.clone().into_os_string(),
        ]));
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let report_file = dir.join("apply.json");
        let mut reportarg = std::ffi::OsString::from("--report=");
        reportarg.push(&report_file);
        let args = vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--dynamic=disable".into(),
            reportarg,
        ];
        ok(&run_without_platform(&args));
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(&report_file).unwrap()).unwrap();
        assert_eq!(report["ok"], true);
        assert_eq!(report["created_tables"], 2);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert!(!stored.config_rows("CONFIG").unwrap().is_empty());
        let params = stored.config_rows("PARAMS").unwrap();
        assert_eq!(
            params
                .iter()
                .filter(|row| row.file_name.ends_with(".si"))
                .count(),
            16
        );
        assert!(params.iter().any(|row| row.file_name == "siVersions"));
        let names: Vec<_> = stored
            .tables()
            .filter(|t| t.name.starts_with("_Reference") || t.name.starts_with("_Document"))
            .map(|t| t.name.clone())
            .collect();
        assert_eq!(names.len(), 2);
        for name in names {
            assert!(stored.rows(&name).unwrap().is_empty());
            assert_eq!(stored.verify_table_indexes(&name).unwrap(), 0);
        }
        drop(stored);
        check_metadata();
        let active_export = dir.join("active");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            dbarg,
            platform_arg,
            active_export.clone().into_os_string(),
        ]));
        assert_same_tree(&staged_export, &active_export, &["ConfigDumpInfo.xml"]);
        let active = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&run_without_platform(&args));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), active);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);
    }
}

/// Shared compact first-publication File XML/CF custody. The cohort-specific
/// callback verifies the exact physical postimage on both routes.
fn own_first_register_roundtrip(
    dir: &Path,
    source: PathBuf,
    platform: &str,
    modern: bool,
    check_tables: impl Fn(&ibcmd_config_apply::portable::PublicationPlan, &mut ibcmd_filedb::FileDb),
) {
    use ibcmd_config_apply::{
        portable::plan_first,
        restructure::bootstrap::{BootstrapOptions, BootstrapProfile},
        snapshot::{ConfigurationSnapshot, StoredTimestamp},
    };
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
    let profile = if modern {
        BootstrapProfile::Platform85
    } else {
        BootstrapProfile::Platform83
    };
    let create = |path: &Path| {
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(path),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]))
    };
    let export = |path: &Path, out: &Path| {
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(path),
            platform_arg.clone(),
            out.as_os_str().to_owned(),
        ]))
    };
    let read = |path: &Path| {
        let mut session = ibcmd_filedb::open_for_write(path).unwrap();
        ibcmd_config_apply::snapshot::file::read(&mut session)
            .unwrap()
            .configuration
    };
    let payloads = |s: &ConfigurationSnapshot| {
        s.params
            .iter()
            .filter(|r| r.name.ends_with(".si") || r.name == "DBNames")
            .map(|r| (r.name.clone(), inflate_complete_row(&r.bytes).unwrap()))
            .collect::<BTreeMap<_, _>>()
    };
    let apply = |path: &Path, tag: &str| {
        let staged = read(path);
        let staged_export = dir.join(format!("{tag}-staged"));
        export(path, &staged_export);
        let expected = plan_first(
            &staged,
            &BootstrapOptions {
                profile,
                ..Default::default()
            },
            &StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
        )
        .unwrap();
        let db_file = path.join("1Cv8.1CD");
        let before = fs::read(&db_file).unwrap();
        let backup = ibcmd_filedb::backup_file(path);
        let old_backup = fs::read(&backup).unwrap();
        let args = [
            "infobase".into(),
            "config".into(),
            "apply".into(),
            db_path(path),
            platform_arg.clone(),
            "--dynamic=disable".into(),
        ];
        let result = run_without_platform(&args);
        if !result.status.success() {
            assert_eq!(fs::read(&db_file).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), old_backup);
        }
        ok(&result);
        assert_eq!(fs::read(&backup).unwrap(), before);
        let active = read(path);
        let actual = payloads(&active);
        assert_eq!(actual.len(), 17);
        assert_eq!(actual, payloads(expected.output()));
        assert_eq!(active.published_schema, expected.output().published_schema);
        assert!(active.staged.is_empty());
        let active_rows = |s: &ConfigurationSnapshot| {
            s.active
                .iter()
                .map(|r| ((r.name.clone(), r.part), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(active_rows(&active), active_rows(expected.output()));
        let mut stored = ibcmd_filedb::FileDb::open(path).unwrap();
        check_tables(&expected, &mut stored);
        drop(stored);
        let active_export = dir.join(format!("{tag}-active"));
        export(path, &active_export);
        assert_same_tree(&staged_export, &active_export, &["ConfigDumpInfo.xml"]);
        let published = fs::read(&db_file).unwrap();
        ok(&run_without_platform(&args));
        assert_eq!(fs::read(&db_file).unwrap(), published);
        assert_eq!(fs::read(&backup).unwrap(), before);
        (actual, active.published_schema, active_export)
    };
    let xml_db = dir.join("xml");
    create(&xml_db);
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "import".into(),
        db_path(&xml_db),
        platform_arg.clone(),
        source.into_os_string(),
    ]));
    let (xml_params, xml_schema, xml_export) = apply(&xml_db, "xml");
    let cf = dir.join("registers.cf");
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "save".into(),
        db_path(&xml_db),
        platform_arg.clone(),
        "--db".into(),
        cf.clone().into_os_string(),
    ]));
    let cf_db = dir.join("cf");
    create(&cf_db);
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "load".into(),
        db_path(&cf_db),
        platform_arg.clone(),
        cf.into_os_string(),
    ]));
    let (cf_params, cf_schema, cf_export) = apply(&cf_db, "cf");
    assert_eq!(xml_params, cf_params);
    assert_eq!(xml_schema, cf_schema);
    assert_same_tree(&xml_export, &cf_export, &["ConfigDumpInfo.xml"]);
}

#[test]
fn own_file_initial_declared_separation_refuses_publication_on_both_profiles() {
    use common_attribute_source::Mode;
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        for mode in [Mode::SeparationIndependent, Mode::SeparationSimultaneous] {
            let dir = scratch("own-first-declared-separation-refusal");
            let source = ordinary_first_source(&dir, modern);
            let root_path = source.join("Configuration.xml");
            let mut root = fs::read(&root_path).unwrap();
            let mut files = Vec::new();
            common_attribute_source::append(
                &source,
                &fixtures().join("../1c-fixtures/coverage"),
                modern,
                &mut root,
                &mut files,
                mode,
            );
            fs::write(root_path, root).unwrap();
            for (path, bytes) in files {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes.as_slice()).unwrap();
            }
            let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
            let create = |path: &Path| {
                ok(&run_without_platform(&[
                    "infobase".into(),
                    "create".into(),
                    db_path(path),
                    platform_arg.clone(),
                    "--locale=en_US".into(),
                    "--create-database".into(),
                ]))
            };
            let verify = |path: &Path| {
                let db_file = path.join("1Cv8.1CD");
                let backup = ibcmd_filedb::backup_file(path);
                let snapshot = || {
                    let mut session = ibcmd_filedb::open_for_write(path).unwrap();
                    ibcmd_config_apply::snapshot::file::read(&mut session)
                        .unwrap()
                        .configuration
                };
                let original = snapshot();
                let data = fs::read(&db_file).unwrap();
                let saved_backup = fs::read(&backup).unwrap();
                assert!(!original.staged.is_empty());
                let args = [
                    "infobase".into(),
                    "config".into(),
                    "apply".into(),
                    db_path(path),
                    platform_arg.clone(),
                    "--dynamic=disable".into(),
                ];
                for _ in 0..2 {
                    let result = run_without_platform(&args);
                    assert!(!result.status.success());
                    assert!(
                        String::from_utf8_lossy(&result.stderr)
                            .contains("complete verified system schema"),
                        "{platform}/{mode:?}: {}",
                        String::from_utf8_lossy(&result.stderr)
                    );
                    assert_eq!(snapshot(), original);
                    assert_eq!(fs::read(&db_file).unwrap(), data);
                    assert_eq!(fs::read(&backup).unwrap(), saved_backup);
                }
            };
            let xml_db = dir.join("xml");
            create(&xml_db);
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&xml_db),
                platform_arg.clone(),
                source.into_os_string(),
            ]));
            verify(&xml_db);
            let cf = dir.join("declared-separation.cf");
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "save".into(),
                db_path(&xml_db),
                platform_arg.clone(),
                cf.clone().into_os_string(),
            ]));
            let cf_db = dir.join("cf");
            create(&cf_db);
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "load".into(),
                db_path(&cf_db),
                platform_arg.clone(),
                cf.into_os_string(),
            ]));
            verify(&cf_db);
        }
    }
}

#[test]
fn own_file_first_common_attribute_publication_xml_and_cf_both_profiles() {
    use common_attribute_source::Mode;
    use ibcmd_restructure::{configuration_service::inflate_complete_row, names::DbNames};
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        for (mode, ir, ar) in [
            (Mode::Automatic, true, true),
            (Mode::PlainIndex, false, true),
            (Mode::Indexed, false, false),
        ] {
            let dir = scratch("own-first-common-attribute");
            let source = ordinary_first_source(&dir, modern);
            let path = source.join("Configuration.xml");
            let mut root = fs::read(&path).unwrap();
            let coverage = fixtures().join("../1c-fixtures/coverage");
            let mut files = Vec::new();
            if ir {
                information_register_source::append(
                    &source,
                    &coverage,
                    modern,
                    &mut root,
                    &mut files,
                    information_register_source::Case::Plain,
                );
            }
            if ar {
                accumulation_register_source::append(
                    &source,
                    &coverage,
                    modern,
                    &mut root,
                    &mut files,
                    accumulation_register_source::Case::Plain,
                );
            }
            common_attribute_source::append(
                &source, &coverage, modern, &mut root, &mut files, mode,
            );
            fs::write(path, root).unwrap();
            for (path, bytes) in files {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes.as_slice()).unwrap();
            }
            own_first_register_roundtrip(&dir, source, platform, modern, |expected, stored| {
                let names = expected
                    .output()
                    .params
                    .iter()
                    .find(|r| r.name == "DBNames")
                    .unwrap();
                let names = DbNames::parse(&inflate_complete_row(&names.bytes).unwrap()).unwrap();
                let id = uuid::Uuid::from_u128(if mode == Mode::PlainIndex {
                    0x820001
                } else {
                    0x820002
                })
                .to_string();
                let prefix = format!("_Fld{}", names.number_of(&id, "Fld").unwrap());
                for table in expected.created_tables() {
                    assert_eq!(
                        stored.verify_table_indexes(&table.name).unwrap(),
                        stored.rows(&table.name).unwrap().len()
                    );
                }
                for family in ["_Reference", "_Document", "_InfoRg", "_AccumRg"] {
                    if (family == "_InfoRg" && !ir) || (family == "_AccumRg" && !ar) {
                        continue;
                    }
                    assert!(
                        expected
                            .created_tables()
                            .iter()
                            .filter(|table| table.name.starts_with(family)
                                && !table.name.contains("_VT"))
                            .any(|table| table
                                .columns
                                .iter()
                                .any(|column| column.name.starts_with(&prefix))),
                        "{platform}/{mode:?}/{family}"
                    );
                }
            });
        }
    }
}

#[test]
fn own_file_first_information_register_publication_xml_and_cf_both_profiles() {
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("own-first-information-register");
        let source = ordinary_first_source(&dir, modern);
        let root_path = source.join("Configuration.xml");
        let mut root = fs::read(&root_path).unwrap();
        let mut files = Vec::new();
        information_register_source::append(
            &source,
            &fixtures().join("../1c-fixtures/coverage"),
            modern,
            &mut root,
            &mut files,
            information_register_source::Case::Complete,
        );
        fs::write(root_path, root).unwrap();
        for (path, bytes) in files {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes.as_slice()).unwrap();
        }

        own_first_register_roundtrip(&dir, source, platform, modern, |expected, stored| {
            assert!(
                expected
                    .created_tables()
                    .iter()
                    .any(|t| t.name.starts_with("_InfoRg"))
            );
            assert!(
                expected
                    .created_tables()
                    .iter()
                    .any(|t| t.name.starts_with("_InfoRgSL"))
            );
            assert!(
                expected
                    .created_tables()
                    .iter()
                    .any(|t| t.name.starts_with("_InfoRgSF"))
            );
            for table in expected.created_tables() {
                assert!(
                    stored.rows(&table.name).unwrap().is_empty(),
                    "{}",
                    table.name
                );
                assert_eq!(
                    stored.verify_table_indexes(&table.name).unwrap(),
                    0,
                    "{}",
                    table.name
                );
            }
        });
    }
}

#[test]
fn own_file_first_accumulation_register_publication_xml_and_cf_both_profiles() {
    use accumulation_register_source::Case;
    use ibcmd_filedb::{Cell, FieldKind, Timestamp};
    use ibcmd_restructure::{
        initial::InitialValue,
        schema::{DbSchema, declared_indexes_lossless, implicit_indexes},
    };
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        for case in accumulation_register_source::CONTROL_CASES
            .iter()
            .copied()
            .filter(|case| {
                matches!(
                    case,
                    Case::All
                        | Case::MembersTurnover
                        | Case::SplitMembers
                        | Case::IndexedPlain
                        | Case::Collision
                )
            })
        {
            let dir = scratch("own-first-accumulation-register");
            let source = ordinary_first_source(&dir, modern);
            let path = source.join("Configuration.xml");
            let mut root = fs::read(&path).unwrap();
            let mut files = Vec::new();
            accumulation_register_source::append(
                &source,
                &fixtures().join("../1c-fixtures/coverage"),
                modern,
                &mut root,
                &mut files,
                case,
            );
            fs::write(path, root).unwrap();
            for (path, bytes) in files {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes.as_slice()).unwrap();
            }
            own_first_register_roundtrip(&dir, source, platform, modern, |expected, stored| {
                let schema = DbSchema::parse(&expected.output().published_schema).unwrap();
                let split = matches!(case, Case::All | Case::SplitMembers);
                assert_eq!(expected.initial_rows().len(), usize::from(split));
                assert!(
                    expected
                        .created_tables()
                        .iter()
                        .any(|t| t.name.starts_with("_AccumRgOpt"))
                );
                for table in expected.created_tables() {
                    let rows = expected
                        .initial_rows_for(&table.name)
                        .map(|group| {
                            group
                                .rows()
                                .iter()
                                .map(|row| {
                                    row.iter()
                                        .map(|v| match v {
                                            InitialValue::Binary16(bytes) => {
                                                Cell::Binary(bytes.to_vec())
                                            }
                                            InitialValue::Boolean(value) => Cell::Bool(*value),
                                            InitialValue::UnsignedDecimal(value) => {
                                                Cell::Number(value.to_string())
                                            }
                                            InitialValue::EmptyDateTime => {
                                                Cell::DateTime(Timestamp([0; 7]))
                                            }
                                            InitialValue::LogicalDateTime(value) => {
                                                assert_eq!(
                                                    value.bcd(),
                                                    [0x39, 0x99, 0x11, 0x01, 0, 0, 0]
                                                );
                                                Cell::DateTime(Timestamp(value.bcd()))
                                            }
                                            _ => panic!("unexpected accumulation seed type {v:?}"),
                                        })
                                        .collect::<Vec<_>>()
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    let stored_rows = stored.rows(&table.name).unwrap();
                    assert_eq!(stored_rows, rows, "{platform}/{case:?}/{}", table.name);
                    if table.name.starts_with("_AccumRg") {
                        let actual = stored.table(&table.name).unwrap();
                        let view = schema.named(table.name.strip_prefix('_').unwrap()).unwrap();
                        let mut indexes = declared_indexes_lossless(&view, None).unwrap();
                        indexes.extend(implicit_indexes(&view, None).unwrap());
                        assert_eq!(
                            actual
                                .fields
                                .iter()
                                .map(|f| f.name.as_str())
                                .collect::<Vec<_>>(),
                            table
                                .columns
                                .iter()
                                .map(|c| c.name.to_uppercase())
                                .collect::<Vec<_>>()
                        );
                        assert_eq!(
                            actual.indexes.len(),
                            indexes.len(),
                            "{case:?}/{}",
                            table.name
                        );
                        for (index, expected_index) in actual.indexes.iter().zip(&indexes) {
                            assert_eq!(index.name, expected_index.name.to_uppercase());
                            assert_eq!(index.unique, expected_index.unique);
                            let expected_fields = expected_index
                                .columns
                                .iter()
                                .map(|name| {
                                    let name = name.to_uppercase();
                                    let field =
                                        actual.fields.iter().find(|f| f.name == name).unwrap();
                                    (
                                        name,
                                        if matches!(
                                            field.kind,
                                            FieldKind::Binary
                                                | FieldKind::FixedString
                                                | FieldKind::VarString
                                        ) {
                                            field.length
                                        } else {
                                            0
                                        },
                                    )
                                })
                                .collect::<Vec<_>>();
                            assert_eq!(
                                index
                                    .fields
                                    .iter()
                                    .map(|f| (f.name.clone(), f.length))
                                    .collect::<Vec<_>>(),
                                expected_fields
                            );
                        }
                        assert_eq!(
                            stored.verify_table_indexes(&table.name).unwrap(),
                            rows.len() * indexes.len()
                        );
                    } else {
                        assert!(stored_rows.is_empty());
                        assert_eq!(stored.verify_table_indexes(&table.name).unwrap(), 0);
                    }
                }
            });
        }
    }
}

#[test]
fn own_file_first_apply_publishes_defined_types_and_alias_members_on_both_profiles() {
    use defined_type_source::Case;
    use ibcmd_config_apply::{
        portable::plan_first,
        restructure::bootstrap::{BootstrapOptions, BootstrapProfile},
        snapshot::StoredTimestamp,
    };
    use ibcmd_restructure::{
        brace::NIL_UUID, configuration_service::inflate_complete_row, names::DbNames,
    };
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let profile = if modern {
            BootstrapProfile::Platform85
        } else {
            BootstrapProfile::Platform83
        };
        for case in [
            Case::Standalone,
            Case::MixedDefined,
            Case::DirectConsumers,
            Case::AliasConsumers,
        ] {
            let dir = scratch("own-first-defined-type");
            let source = ordinary_first_source(&dir, modern);
            let root_path = source.join("Configuration.xml");
            let mut root = fs::read(&root_path).unwrap();
            let mut files = Vec::new();
            if case == Case::Standalone {
                root = String::from_utf8(root)
                    .unwrap()
                    .replace("<Catalog>CovTemplate</Catalog>", "")
                    .replace("<Document>CovTemplate</Document>", "")
                    .into_bytes();
                for family in ["Catalogs", "Documents"] {
                    fs::remove_file(source.join(format!("{family}/CovTemplate.xml"))).unwrap();
                }
            } else {
                for family in ["Catalogs", "Documents"] {
                    let path = source.join(format!("{family}/CovTemplate.xml"));
                    files.push((path.clone(), std::sync::Arc::new(fs::read(path).unwrap())));
                }
            }
            defined_type_source::append(
                &source,
                &fixtures().join("../1c-fixtures/coverage"),
                modern,
                &mut root,
                &mut files,
                case,
            );
            fs::write(root_path, root).unwrap();
            for (path, bytes) in files {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes.as_slice()).unwrap();
            }
            let db = dir.join("base");
            let dbarg = db_path(&db);
            let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                dbarg.clone(),
                platform_arg.clone(),
                "--locale=en_US".into(),
                "--create-database".into(),
            ]));
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                dbarg.clone(),
                platform_arg.clone(),
                source.into_os_string(),
            ]));
            let staged_export = dir.join("staged");
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                dbarg.clone(),
                platform_arg.clone(),
                staged_export.clone().into_os_string(),
            ]));
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            let staged = ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration;
            drop(session);
            let expected = plan_first(
                &staged,
                &BootstrapOptions {
                    profile,
                    ..Default::default()
                },
                &StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
            )
            .unwrap();
            let preimage = fs::read(db.join("1Cv8.1CD")).unwrap();
            let backup_path = ibcmd_filedb::backup_file(&db);
            let old_backup = fs::read(&backup_path).unwrap();
            let args = vec![
                "infobase".into(),
                "config".into(),
                "apply".into(),
                dbarg.clone(),
                platform_arg.clone(),
                "--dynamic=disable".into(),
            ];
            let result = run_without_platform(&args);
            if !result.status.success() {
                assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), preimage);
                assert_eq!(fs::read(&backup_path).unwrap(), old_backup);
            }
            ok(&result);
            assert_eq!(fs::read(&backup_path).unwrap(), preimage);
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            let active = ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration;
            drop(session);
            let payloads = |s: &ibcmd_config_apply::snapshot::ConfigurationSnapshot| {
                s.params
                    .iter()
                    .filter(|row| row.name.ends_with(".si") || row.name == "DBNames")
                    .map(|row| {
                        assert_eq!(row.part, 0);
                        (row.name.clone(), inflate_complete_row(&row.bytes).unwrap())
                    })
                    .collect::<BTreeMap<_, _>>()
            };
            let actual_payloads = payloads(&active);
            assert_eq!(actual_payloads.len(), 17);
            assert_eq!(actual_payloads, payloads(expected.output()));
            assert_eq!(active.published_schema, expected.output().published_schema);
            assert!(active.staged.is_empty());
            let active_rows = |s: &ibcmd_config_apply::snapshot::ConfigurationSnapshot| {
                s.active
                    .iter()
                    .map(|row| ((row.name.clone(), row.part), row.bytes.clone()))
                    .collect::<BTreeMap<_, _>>()
            };
            assert_eq!(active_rows(&active), active_rows(expected.output()));
            let names = DbNames::parse(&actual_payloads["DBNames"]).unwrap();
            if case == Case::Standalone {
                assert!(expected.created_tables().is_empty());
                let before = staged
                    .params
                    .iter()
                    .find(|row| row.name == "DBNames")
                    .unwrap();
                let before = DbNames::parse(&inflate_complete_row(&before.bytes).unwrap()).unwrap();
                assert_eq!(names.max, before.max + 1);
                assert_eq!(names.number_of(NIL_UUID, "Consts"), Some(before.max + 1));
                assert_eq!(active.published_schema, staged.published_schema);
            } else {
                assert!(names.number_of(NIL_UUID, "Consts").is_some());
                assert_eq!(
                    expected.created_tables().len(),
                    if matches!(case, Case::DirectConsumers | Case::AliasConsumers) {
                        8
                    } else {
                        6
                    }
                );
            }
            let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
            for table in expected.created_tables() {
                let name = &table.name;
                assert!(stored.rows(name).unwrap().is_empty(), "{name}");
                assert_eq!(stored.verify_table_indexes(name).unwrap(), 0);
            }
            drop(stored);
            let active_export = dir.join("active");
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                dbarg.clone(),
                platform_arg.clone(),
                active_export.clone().into_os_string(),
            ]));
            assert_same_tree(&staged_export, &active_export, &["ConfigDumpInfo.xml"]);
            if case == Case::AliasConsumers {
                for folder in ["Catalogs", "Documents"] {
                    let xml =
                        fs::read_to_string(active_export.join(format!("{folder}/CovTemplate.xml")))
                            .unwrap();
                    for name in ["CovTemplate", "CovNetworkMixed", "CovOwnedProductType"] {
                        assert!(
                            xml.contains(&format!(
                                "<v8:TypeSet>cfg:DefinedType.{name}</v8:TypeSet>"
                            ))
                        );
                    }
                }
            }
            let published = fs::read(db.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), published);
            assert_eq!(fs::read(&backup_path).unwrap(), preimage);
        }
    }
}

#[test]
fn own_file_first_apply_publishes_static_registry_cohort_on_both_profiles() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};
    use ibcmd_restructure::service_cache::rows::REGISTRY;
    let mut refused = Vec::new();
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let mut control = None;
        for mixed in [false, true] {
            let dir = scratch("own-first-static-registry");
            let source = ordinary_first_source(&dir, modern);
            let mut owners = Vec::new();
            if mixed {
                let root_path = source.join("Configuration.xml");
                let mut root = fs::read(&root_path).unwrap();
                let mut files = Vec::new();
                owners = static_registry_source::append(
                    &source,
                    &fixtures().join("../1c-fixtures/coverage"),
                    modern,
                    &mut root,
                    &mut files,
                );
                fs::write(root_path, root).unwrap();
                for (path, bytes) in files {
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, bytes.as_slice()).unwrap();
                }
            }
            let db = dir.join("base");
            let dbarg = db_path(&db);
            let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                dbarg.clone(),
                platform_arg.clone(),
                "--locale=en_US".into(),
                "--create-database".into(),
            ]));
            let before_import = fs::read(db.join("1Cv8.1CD")).unwrap();
            let pre_import_backup = fs::read(ibcmd_filedb::backup_file(&db)).ok();
            let imported = run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                dbarg.clone(),
                platform_arg.clone(),
                source.into_os_string(),
            ]);
            if !imported.status.success() && mixed {
                assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before_import);
                assert_eq!(
                    fs::read(ibcmd_filedb::backup_file(&db)).ok(),
                    pre_import_backup
                );
                refused.push(format!(
                    "{platform} import: {}",
                    String::from_utf8_lossy(&imported.stderr)
                ));
                continue;
            }
            ok(&imported);
            let staged_export = dir.join("staged");
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                dbarg.clone(),
                platform_arg.clone(),
                staged_export.clone().into_os_string(),
            ]));
            let before = fs::read(db.join("1Cv8.1CD")).unwrap();
            let backup_path = ibcmd_filedb::backup_file(&db);
            let old_backup = fs::read(&backup_path).unwrap();
            let report_file = dir.join("apply.json");
            let mut reportarg = std::ffi::OsString::from("--report=");
            reportarg.push(&report_file);
            let args = vec![
                "infobase".into(),
                "config".into(),
                "apply".into(),
                dbarg.clone(),
                platform_arg.clone(),
                "--dynamic=disable".into(),
                reportarg,
            ];
            let result = run_without_platform(&args);
            if !result.status.success() && mixed {
                assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
                assert_eq!(fs::read(&backup_path).unwrap(), old_backup);
                refused.push(format!(
                    "{platform}: {}",
                    String::from_utf8_lossy(&result.stderr)
                ));
                continue;
            }
            ok(&result);
            let report: serde_json::Value =
                serde_json::from_slice(&fs::read(&report_file).unwrap()).unwrap();
            assert_eq!(report["created_tables"], 2);
            assert_eq!(fs::read(&backup_path).unwrap(), before);
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            let snapshot = ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration;
            drop(session);
            let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
            let mut table_names = stored
                .tables()
                .map(|table| table.name.clone())
                .collect::<Vec<_>>();
            table_names.sort();
            let application = table_names
                .iter()
                .filter(|name| name.starts_with("_Reference") || name.starts_with("_Document"))
                .collect::<Vec<_>>();
            assert_eq!(application.len(), 2);
            for name in application {
                assert!(stored.rows(name).unwrap().is_empty());
                assert_eq!(stored.verify_table_indexes(name).unwrap(), 0);
            }
            drop(stored);
            assert!(snapshot.staged.is_empty());
            let row = |name: &str| {
                snapshot
                    .active
                    .iter()
                    .find(|row| row.name == name && row.part == 0)
                    .unwrap()
            };
            let root_id = parse_root_plain(&inflate_complete_row(&row("root").bytes).unwrap())
                .unwrap()
                .configuration_uuid;
            let tree = ibcmd_restructure::brace::parse_row_strict(
                &inflate_complete_row(&row(&root_id).bytes).unwrap(),
            )
            .unwrap();
            let mut payloads = snapshot
                .params
                .iter()
                .filter(|row| row.name.ends_with(".si") || row.name == "DBNames")
                .map(|row| {
                    assert_eq!(row.part, 0);
                    (row.name.clone(), inflate_complete_row(&row.bytes).unwrap())
                })
                .collect::<BTreeMap<_, _>>();
            let registry = payloads.remove(REGISTRY).unwrap();
            assert_eq!(payloads.len(), 16); // fifteen other SI plus DBNames
            static_registry_source::assert_registry(&tree, &registry, &owners);
            if mixed {
                let (before_payloads, before_schema, before_tables) = control.as_ref().unwrap();
                assert_eq!(&payloads, before_payloads);
                assert_eq!(&snapshot.published_schema, before_schema);
                assert_eq!(&table_names, before_tables);
            } else {
                control = Some((payloads, snapshot.published_schema, table_names));
            }
            let active_export = dir.join("active");
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                dbarg,
                platform_arg,
                active_export.clone().into_os_string(),
            ]));
            assert_same_tree(&staged_export, &active_export, &["ConfigDumpInfo.xml"]);
            for owner in &owners {
                use ibcmd_metadata_model::metadata_model::{
                    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
                    xml::MetadataXml,
                };
                let folder = ROOT_COLLECTIONS
                    .iter()
                    .chain(NESTED_COLLECTIONS)
                    .find_map(|(folder, kind)| (*kind == owner.kind).then_some(*folder))
                    .unwrap();
                let path = active_export
                    .join(folder)
                    .join(format!("{}.xml", owner.name));
                let bytes = fs::read(&path).unwrap();
                let model = MetadataXml::parse(&bytes).unwrap();
                assert_eq!(
                    model.object().unwrap().attr("uuid"),
                    Some(owner.uuid.as_str())
                );
            }
            let active = fs::read(db.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), active);
            assert_eq!(fs::read(&backup_path).unwrap(), before);
        }
    }
    assert!(
        refused.is_empty(),
        "measured static registry File cohort refused: {refused:?}"
    );
}

#[test]
fn own_file_existing_module_apply_on_both_exact_profiles() {
    exercise_file_existing_module_apply(false);
}

#[test]
fn own_file_existing_module_apply_accepts_native_counted_prefix_on_both_profiles() {
    exercise_file_existing_module_apply(true);
}

/// Reproduce the native ordinary database map from #390: no embedded
/// service pairs and a measured one-/two-pair count deficit. Every physical
/// object and body entry is retained; this is not a generated first map.
fn native_counted_prefix(rows: &mut [ibcmd_filedb::ConfigRow], deficit: usize) {
    let row = rows
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    let plain =
        ibcmd_restructure::configuration_service::inflate_complete_row(&row.binary).unwrap();
    let mut versions =
        ibcmd_restructure::configuration_service::parse_versions_plain(&plain).unwrap();
    versions
        .entries
        .retain(|name, _| !matches!(name.as_str(), "root" | "version" | "versions"));
    let count = versions.entries.len() + 1 - deficit;
    assert!(count > 0);
    let mut text = format!("\u{feff}{{1,{count},\"\",{}", versions.generation);
    for (name, generation) in versions.entries {
        text.push_str(&format!(",\"{name}\",{generation}"));
    }
    text.push('}');
    row.binary = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
    row.data_size = row.binary.len() as u64;
}

fn assert_refused_apply_preserves_file(db: &Path, platform: &std::ffi::OsString) {
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(db)).unwrap();
    let result = run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "apply".into(),
        db_path(db),
        platform.clone(),
        "--dynamic=disable".into(),
    ]);
    assert!(
        !result.status.success(),
        "inconsistent ordinary stage was published"
    );
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(db)).unwrap(), backup);
}

fn corrupt_native_prefix(
    rows: &mut [ibcmd_filedb::ConfigRow],
    what: &str,
    active_generation: &str,
) {
    let row = rows
        .iter_mut()
        .find(|row| row.file_name == "versions")
        .unwrap();
    let plain =
        ibcmd_restructure::configuration_service::inflate_complete_row(&row.binary).unwrap();
    let mut text = String::from_utf8(plain).unwrap();
    match what {
        "count" => {
            let map =
                ibcmd_restructure::configuration_service::parse_native_database_versions_plain(
                    text.as_bytes(),
                )
                .unwrap();
            let start = text.find("{1,").unwrap() + 3;
            let end = start + text[start..].find(',').unwrap();
            text.replace_range(start..end, &(map.entries.len() + 2).to_string());
        }
        "unbound" => {
            assert_eq!(text.pop(), Some('}'));
            text.push_str(
                ",\"00000000-0000-4000-8000-000000000099\",00000000-0000-4000-8000-000000000098}",
            );
        }
        "reuse" => {
            let start = text.find(",\"\",").unwrap() + 4;
            text.replace_range(start..start + 36, active_generation);
        }
        _ => unreachable!(),
    }
    row.binary = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
    row.data_size = row.binary.len() as u64;
}

fn exercise_file_existing_module_apply(native_prefix: bool) {
    use ibcmd_filedb::{
        Cell, Field, FieldKind, IndexDefinition, IndexField, Mutation, TableDefinition,
    };
    for platform in ["8.3.27.2214", "8.5.1.1529"] {
        let dir = scratch("existing-module-apply");
        let db = dir.join("base");
        let dbarg = db_path(&db);
        let platformarg = std::ffi::OsString::from(format!("--platform={platform}"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platformarg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let source = dir.join("source");
        let mut input = files(&fixtures().join("tiny-source"));
        if platform.starts_with("8.3.") {
            input.retain(|path, _| path.starts_with("CommonModules/"));
            input.extend(files(&fixtures().join("empty-xml-8.3.27")));
            input.remove("ConfigDumpInfo.xml");
            let configuration = input.get_mut("Configuration.xml").unwrap();
            *configuration = String::from_utf8(configuration.clone())
                .unwrap()
                .replace(
                    "</ChildObjects>",
                    "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
                )
                .into_bytes();
        }
        for (path, mut content) in input {
            if platform.starts_with("8.3.") && path.ends_with(".xml") {
                content = String::from_utf8(content)
                    .unwrap()
                    .replace("version=\"2.21\"", "version=\"2.20\"")
                    .replace(
                        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                        "",
                    )
                    .into_bytes();
            }
            let target = source.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, content).unwrap();
        }
        let import = |path: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                dbarg.clone(),
                platformarg.clone(),
                path.to_owned().into_os_string(),
            ])
        };
        let apply = |target: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(target),
                platformarg.clone(),
                "--dynamic=disable".into(),
            ])
        };
        let export = |path: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                dbarg.clone(),
                platformarg.clone(),
                path.to_owned().into_os_string(),
            ])
        };
        ok(&import(&source));
        if native_prefix {
            // Native prefix admission only applies to an existing ordinary
            // database; an own generated first map must retain exact count.
            let rejected = dir.join("native-prefix-first-refusal");
            fs::create_dir(&rejected).unwrap();
            fs::copy(db.join("1Cv8.1CD"), rejected.join("1Cv8.1CD")).unwrap();
            let mut session = ibcmd_filedb::open_for_write(&rejected).unwrap();
            let mut stage = session.config_rows("CONFIGSAVE").unwrap();
            native_counted_prefix(&mut stage, 1);
            session.replace("CONFIGSAVE", &stage).unwrap();
            assert_refused_apply_preserves_file(&rejected, &platformarg);
        }
        ok(&apply(&db));

        // Ordinary unrelated user data and an index must be preserved exactly.
        let definition = TableDefinition {
            name: "APPLYCONTROL".into(),
            fields: vec![Field {
                name: "ID".into(),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![IndexDefinition {
                name: "CONTROLKEY".into(),
                unique: true,
                fields: vec![IndexField {
                    name: "ID".into(),
                    length: 16,
                }],
            }],
        };
        let control = vec![vec![Cell::Binary(vec![17; 16])]];
        ibcmd_filedb::open_for_write(&db)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &definition,
                rows: &control,
            }])
            .unwrap();
        let baseline = dir.join("before-export");
        ok(&export(&baseline));
        let expected_before = files(&baseline);
        let (path, content) = expected_before
            .iter()
            .find(|(path, _)| path.ends_with("/Module.bsl"))
            .unwrap();
        let text = String::from_utf8(content.clone()).unwrap();
        let changed = text.replace("Возврат 42;", "Возврат 43;");
        assert_ne!(text, changed);
        fs::write(baseline.join(path), changed.as_bytes()).unwrap();
        // Import the fresh own export using normal verification (not a native fallback).
        ok(&import(&baseline));
        if native_prefix {
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            let mut active = session.config_rows("CONFIG").unwrap();
            let mut staged = session.config_rows("CONFIGSAVE").unwrap();
            native_counted_prefix(&mut active, 1);
            native_counted_prefix(&mut staged, 2);
            session
                .replace_tables(&[("CONFIG", &active), ("CONFIGSAVE", &staged)])
                .unwrap();
            let active_versions = active
                .iter()
                .find(|row| row.file_name == "versions")
                .unwrap();
            let active_map =
                ibcmd_restructure::configuration_service::parse_native_database_versions_plain(
                    &ibcmd_restructure::configuration_service::inflate_complete_row(
                        &active_versions.binary,
                    )
                    .unwrap(),
                )
                .unwrap();
            for what in ["count", "unbound", "reuse", "compatibility"] {
                let rejected = dir.join(format!("native-prefix-{what}-refusal"));
                fs::create_dir(&rejected).unwrap();
                fs::copy(db.join("1Cv8.1CD"), rejected.join("1Cv8.1CD")).unwrap();
                let mut session = ibcmd_filedb::open_for_write(&rejected).unwrap();
                let mut active = session.config_rows("CONFIG").unwrap();
                let mut stage = session.config_rows("CONFIGSAVE").unwrap();
                if what == "compatibility" {
                    let wrong = if platform.starts_with("8.3.") {
                        "{{216,0,{80324,0}}}"
                    } else {
                        "{{216,0,{80327,0}}}"
                    };
                    for row in active
                        .iter_mut()
                        .chain(&mut stage)
                        .filter(|row| row.file_name == "version")
                    {
                        row.binary = ibcmd_module_blob::deflate_raw(wrong.as_bytes()).unwrap();
                        row.data_size = row.binary.len() as u64;
                    }
                } else {
                    corrupt_native_prefix(&mut stage, what, &active_map.generation);
                }
                session
                    .replace_tables(&[("CONFIG", &active), ("CONFIGSAVE", &stage)])
                    .unwrap();
                assert_refused_apply_preserves_file(&rejected, &platformarg);
            }
        }
        let staged_export = dir.join("staged-export");
        ok(&export(&staged_export));
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&db);
        let prior_backup = fs::read(&backup).unwrap();
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        let params = stored.config_rows("PARAMS").unwrap();
        let schema = stored.rows("DBSCHEMA").unwrap();
        let schema_storage = stored.rows("SCHEMASTORAGE").unwrap();
        let pending = stored.config_rows("CONFIGSAVE").unwrap();
        let active = stored.config_rows("CONFIG").unwrap();
        let mut staged = pending.clone();
        let mut expected_active = active.clone();
        let renamed = staged
            .iter()
            .map(|row| row.file_name.to_lowercase())
            .collect::<std::collections::BTreeSet<_>>();
        expected_active.retain(|row| !renamed.contains(&row.file_name.to_lowercase()));
        staged.retain(|row| !row.file_name.eq_ignore_ascii_case("deleted"));
        expected_active.extend(staged);
        let original_files = stored.config_rows("FILES").unwrap();
        let mobile = original_files
            .iter()
            .filter(|r| r.file_name.eq_ignore_ascii_case("MobileVersions.dat"))
            .cloned()
            .collect::<Vec<_>>();
        let retained_files = original_files
            .into_iter()
            .filter(|r| !r.file_name.eq_ignore_ascii_case("MobileVersions.dat"))
            .collect::<Vec<_>>();
        assert_eq!(stored.verify_table_indexes("APPLYCONTROL").unwrap(), 1);
        // The CLI runs in a different process, so a POSIX reader also blocks it.
        let blocked = apply(&db);
        drop(stored);
        assert!(
            !blocked.status.success(),
            "{platform}: applied with an active reader"
        );
        let diagnostic = String::from_utf8_lossy(&blocked.stderr);
        let busy = if cfg!(unix) {
            "file database descriptor is busy"
        } else {
            "открыта платформой или другим процессом"
        };
        assert!(diagnostic.contains(busy), "{platform}: {diagnostic}");
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(&backup).unwrap(), prior_backup);
        ok(&apply(&db));
        assert_eq!(fs::read(&backup).unwrap(), before);
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
        let mut actual_active = stored.config_rows("CONFIG").unwrap();
        let sort = |rows: &mut Vec<ibcmd_filedb::ConfigRow>| {
            rows.sort_by_key(|r| (r.file_name.to_lowercase(), r.part_no))
        };
        sort(&mut expected_active);
        sort(&mut actual_active);
        assert_eq!(
            actual_active, expected_active,
            "{platform} exact stage headers and retained rows"
        );
        assert_eq!(stored.config_rows("PARAMS").unwrap(), params);
        assert_eq!(stored.rows("DBSCHEMA").unwrap(), schema);
        assert_eq!(stored.rows("SCHEMASTORAGE").unwrap(), schema_storage);
        let mut next_files = stored.config_rows("FILES").unwrap();
        let next_mobile = next_files
            .iter()
            .filter(|r| r.file_name.eq_ignore_ascii_case("MobileVersions.dat"))
            .cloned()
            .collect::<Vec<_>>();
        next_files.retain(|r| !r.file_name.eq_ignore_ascii_case("MobileVersions.dat"));
        assert_eq!(next_files, retained_files);
        assert!(!mobile.is_empty());
        assert_ne!(next_mobile, mobile);
        assert_eq!(stored.rows("APPLYCONTROL").unwrap(), control);
        assert_eq!(stored.verify_table_indexes("APPLYCONTROL").unwrap(), 1);
        drop(stored);
        let output = dir.join("active-export");
        ok(&export(&output));
        assert_same_tree(&staged_export, &output, &[]);
        assert_eq!(fs::read(output.join(path)).unwrap(), changed.as_bytes());
        let applied = fs::read(db.join("1Cv8.1CD")).unwrap();
        if native_prefix {
            // Empty-stage native repeat is read-only and does not infer or
            // require the target profile used for the preceding publication.
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                dbarg.clone(),
                "--dynamic=disable".into(),
            ]));
        } else {
            ok(&apply(&db));
        }
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), applied);
        assert_eq!(fs::read(&backup).unwrap(), before);

        // Reopen a separate recovery copy. The pre-apply backup must include
        // both the previous publication and the pending module change.
        let restored = dir.join("restored");
        fs::create_dir(&restored).unwrap();
        fs::copy(&backup, restored.join("1Cv8.1CD")).unwrap();
        let mut recovered = ibcmd_filedb::FileDb::open(&restored).unwrap();
        assert_eq!(recovered.config_rows("CONFIG").unwrap(), active);
        assert_eq!(recovered.config_rows("CONFIGSAVE").unwrap(), pending);
        assert_eq!(recovered.rows("APPLYCONTROL").unwrap(), control);
        assert_eq!(recovered.verify_table_indexes("APPLYCONTROL").unwrap(), 1);
        drop(recovered);
        ok(&apply(&restored));
        let mut recovered = ibcmd_filedb::FileDb::open(&restored).unwrap();
        let mut replayed = recovered.config_rows("CONFIG").unwrap();
        sort(&mut replayed);
        assert_eq!(replayed, actual_active);
        assert!(recovered.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert_eq!(recovered.rows("APPLYCONTROL").unwrap(), control);
        assert_eq!(recovered.verify_table_indexes("APPLYCONTROL").unwrap(), 1);
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), applied);
        assert_eq!(fs::read(&backup).unwrap(), before);
    }
}

#[test]
fn own_file_first_apply_requires_platform_for_nonempty_stage_even_at_low_compatibility() {
    // 8.5.1 can store configurations at 8.3.27 compatibility. Compatibility
    // and XML dialect alone must not identify the target publication profile.
    for (platform, modern) in [("8.5.1.1529", true), ("8.3.27.2214", false)] {
        let dir = scratch("named-first-profile");
        let source = ordinary_first_source(&dir, modern);
        if modern {
            let configuration = source.join("Configuration.xml");
            let xml = fs::read_to_string(&configuration).unwrap();
            let original = "<CompatibilityMode>Version8_5_1</CompatibilityMode>";
            let lower = "<CompatibilityMode>Version8_3_27</CompatibilityMode>";
            assert!(xml.contains(original));
            fs::write(configuration, xml.replace(original, lower)).unwrap();
        }
        let db = dir.join("base");
        let dbarg = db_path(&db);
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform_arg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg.clone(),
            platform_arg.clone(),
            source.into_os_string(),
        ]));
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let backup_path = ibcmd_filedb::backup_file(&db);
        let backup = fs::read(&backup_path).unwrap();
        let omitted = vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            dbarg.clone(),
        ];
        let mut xml_only = omitted.clone();
        xml_only.push(if modern {
            "--source-version=2.21".into()
        } else {
            "--source-version=2.20".into()
        });
        let settings = dir.join("settings.json");
        fs::write(
            &settings,
            if modern {
                r#"{"source-version":"2.21"}"#
            } else {
                r#"{"source-version":"2.20"}"#
            },
        )
        .unwrap();
        let mut settings_arg = std::ffi::OsString::from("--settings=");
        settings_arg.push(&settings);
        let mut settings_xml_only = omitted.clone();
        settings_xml_only.push(settings_arg.clone());
        for arguments in [&omitted, &xml_only, &settings_xml_only] {
            let result = run_without_platform(arguments);
            assert!(
                !result.status.success(),
                "unnamed target platform was admitted for {platform}"
            );
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("explicit target platform"),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(fs::read(&backup_path).unwrap(), backup);
        }
        let mut named = omitted.clone();
        if modern {
            named.push(platform_arg);
        } else {
            fs::write(&settings, format!(r#"{{"platform-version":"{platform}"}}"#)).unwrap();
            named.push(settings_arg);
        }
        ok(&run_without_platform(&named));
        let mut opened = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert!(opened.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert!(!opened.config_rows("CONFIG").unwrap().is_empty());
        drop(opened);
        let active = fs::read(db.join("1Cv8.1CD")).unwrap();
        assert_eq!(fs::read(&backup_path).unwrap(), before);
        ok(&run_without_platform(&omitted));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), active);
        assert_eq!(fs::read(&backup_path).unwrap(), before);
    }
}

#[test]
fn first_file_apply_honors_explicit_path_bound_platform() {
    let dir = scratch("first-profile-binding");
    let source = ordinary_first_source(&dir, true);
    let db = dir.join("base");
    let path = db_path(&db);
    let platform: std::ffi::OsString = "--platform=8.5.1.1529".into();
    ok(&run_without_platform(&[
        "infobase".into(),
        "create".into(),
        path.clone(),
        platform.clone(),
        "--create-database".into(),
        "--locale=en_US".into(),
    ]));
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "import".into(),
        path.clone(),
        platform,
        source.clone().into_os_string(),
    ]));
    let active_before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let config = dir.join("ibcmd-rs.toml");
    fs::write(
        &config,
        format!(
            "platform = \"8.3.27.2214\"\n[[database]]\nname = {}\nplatform = \"8.5.1.1529\"\n",
            serde_json::to_string(db.to_str().unwrap()).unwrap()
        ),
    )
    .unwrap();
    let applied = run_without_platform_with_config(
        &["infobase".into(), "config".into(), "apply".into(), path],
        Some(&config),
    );
    ok(&applied);
    let mut opened = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert!(opened.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert!(!opened.config_rows("CONFIG").unwrap().is_empty());
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
        active_before
    );
    drop(opened);

    // Combined creation must select the binding before it makes the base,
    // not discover a conflicting physical profile only at apply time.
    let combined = dir.join("combined");
    fs::write(
        &config,
        format!(
            "platform = \"8.3.27.2214\"\n[[database]]\nname = {}\nplatform = \"8.5.1.1529\"\n",
            serde_json::to_string(combined.to_str().unwrap()).unwrap()
        ),
    )
    .unwrap();
    let mut import_arg = std::ffi::OsString::from("--import=");
    import_arg.push(source);
    let report = dir.join("created.json");
    let mut report_arg = std::ffi::OsString::from("--report=");
    report_arg.push(&report);
    ok(&run_without_platform_with_config(
        &[
            "infobase".into(),
            "create".into(),
            db_path(&combined),
            "--create-database".into(),
            "--locale=en_US".into(),
            import_arg,
            "--apply".into(),
            report_arg,
        ],
        Some(&config),
    ));
    let created: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(created["create"]["ibparams_profile"], "8.5");
    assert_eq!(created["apply"]["nothing_to_apply"], false);
}

#[cfg(windows)]
#[test]
fn create_apply_honors_verbatim_binding_for_missing_file_path() {
    let dir = scratch("verbatim-create-binding");
    let source = ordinary_first_source(&dir, true);
    let db = dir.join("combined");
    let verbatim = fs::canonicalize(&*dir).unwrap().join("combined");
    assert_ne!(db, verbatim);
    assert!(!db.exists());
    let config = dir.join("ibcmd-rs.toml");
    fs::write(
        &config,
        format!(
            "platform = \"8.3.27.2214\"\n[[database]]\nname = {}\nplatform = \"8.5.1.1529\"\n",
            serde_json::to_string(verbatim.to_str().unwrap()).unwrap()
        ),
    )
    .unwrap();
    let mut import_arg = std::ffi::OsString::from("--import=");
    import_arg.push(source);
    let report = dir.join("created.json");
    let mut report_arg = std::ffi::OsString::from("--report=");
    report_arg.push(&report);
    ok(&run_without_platform_with_config(
        &[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            "--create-database".into(),
            "--locale=en_US".into(),
            import_arg,
            "--apply".into(),
            report_arg,
        ],
        Some(&config),
    ));
    let created: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(created["create"]["ibparams_profile"], "8.5");
    assert_eq!(created["apply"]["nothing_to_apply"], false);
}

#[cfg(windows)]
#[test]
fn create_apply_refuses_conflicting_alias_bindings_before_creating_file_path() {
    let dir = scratch("conflicting-create-bindings");
    let source = ordinary_first_source(&dir, true);
    let db = dir.join("combined");
    let verbatim = fs::canonicalize(&*dir).unwrap().join("combined");
    assert_ne!(db, verbatim);
    assert!(!db.exists());
    let config = dir.join("ibcmd-rs.toml");
    fs::write(
        &config,
        format!(
            "[[database]]\nname = {}\nplatform = \"8.5.1.1529\"\n[[database]]\nname = {}\nplatform = \"8.3.27.2214\"\n",
            serde_json::to_string(db.to_str().unwrap()).unwrap(),
            serde_json::to_string(verbatim.to_str().unwrap()).unwrap()
        ),
    )
    .unwrap();
    let mut import_arg = std::ffi::OsString::from("--import=");
    import_arg.push(source);
    let result = run_without_platform_with_config(
        &[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            "--create-database".into(),
            "--locale=en_US".into(),
            import_arg,
            "--apply".into(),
        ],
        Some(&config),
    );
    assert!(
        !db.exists(),
        "conflicting bindings created the database path"
    );
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("conflicting target platform bindings"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn create_import_or_load_and_apply_use_own_file_executor_on_exact_paths() {
    for (platform, modern) in [("8.3.27.2214", false), ("8.5.1.1529", true)] {
        let dir = scratch("create-and-apply");
        let source = ordinary_first_source(&dir, modern);
        let first = dir.join("custom.1CD");
        let second = dir.join("loaded");
        let cf = dir.join("active.cf");
        let report = dir.join("creation.json");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let mut import_arg = std::ffi::OsString::from("--import=");
        import_arg.push(source);
        let mut reportarg = std::ffi::OsString::from("--report=");
        reportarg.push(&report);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&first),
            platform_arg.clone(),
            "--create-database".into(),
            "--locale=en_US".into(),
            import_arg,
            "--apply".into(),
            reportarg,
        ]));
        let created: serde_json::Value =
            serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(created["ok"], true);
        assert_eq!(created["create"]["database_created"], true);
        assert_eq!(created["apply"]["nothing_to_apply"], false);
        assert!(
            !dir.join("1Cv8.1CD").exists(),
            "applied the wrong default file instead of the requested leaf"
        );
        let mut file = ibcmd_filedb::FileDb::open(&first).unwrap();
        assert!(file.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert!(!file.config_rows("CONFIG").unwrap().is_empty());
        drop(file);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "save".into(),
            db_path(&first),
            platform_arg.clone(),
            "--db".into(),
            cf.clone().into_os_string(),
        ]));
        let mut load = std::ffi::OsString::from("--load=");
        load.push(&cf);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&second),
            platform_arg.clone(),
            "--create-database".into(),
            "--locale=en_US".into(),
            load,
            "--apply".into(),
        ]));
        let first_export = dir.join("first");
        let second_export = dir.join("second");
        for (base, export) in [(&first, &first_export), (&second, &second_export)] {
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(base),
                platform_arg.clone(),
                export.clone().into_os_string(),
            ]));
        }
        assert_same_tree(&first_export, &second_export, &["ConfigDumpInfo.xml"]);
        let before = fs::read(second.join("1Cv8.1CD")).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&second)).unwrap();
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "apply".into(),
            db_path(&second),
            platform_arg,
            "--dynamic=disable".into(),
        ]));
        assert_eq!(fs::read(second.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&second)).unwrap(),
            backup
        );
    }
}

#[test]
fn create_and_apply_retains_created_stage_when_first_plan_refuses() {
    let dir = scratch("create-apply-refusal");
    let db = dir.join("base");
    let report = dir.join("create.json");
    let donor = infobase(&dir, "default-button");
    let cf = dir.join("default-button.cf");
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "save".into(),
        db_path(&donor),
        "--platform=8.5.1.1529".into(),
        "--db".into(),
        cf.clone().into_os_string(),
    ]));
    let create = |db: &Path, cf: &Path, report: &Path| {
        let mut load = std::ffi::OsString::from("--load=");
        load.push(cf);
        let mut reportarg = std::ffi::OsString::from("--report=");
        reportarg.push(report);
        run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(db),
            "--platform=8.5.1.1529".into(),
            "--create-database".into(),
            "--locale=en_US".into(),
            load,
            "--apply".into(),
            reportarg,
        ])
    };

    let valid = dir.join("valid");
    ok(&create(&valid, &cf, &dir.join("valid.json")));
    let mut applied = ibcmd_filedb::FileDb::open(&valid).unwrap();
    assert!(!applied.config_rows("CONFIG").unwrap().is_empty());
    assert!(applied.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(applied);

    // Preserve CF framing, the owner and its inventory. Only the managed
    // body is invalid, so it reaches the first planner after staging.
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    let (version, mut entries) = packed_cf_rows(&cf);
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row, service_cache::COMMON_FORM_KIND,
    };
    let identity =
        ibcmd_restructure_engine::restructure::plan::configuration_uuid(&entries["root"]).unwrap();
    let root = ibcmd_metadata_model::metadata_model::brace::parse_row(
        &inflate_complete_row(&entries[&identity]).unwrap(),
    )
    .unwrap();
    let facts =
        ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts(&root)
            .unwrap();
    let form = &facts
        .children
        .iter()
        .find(|(kind, _)| kind == COMMON_FORM_KIND)
        .unwrap()
        .1[0];
    let route = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .route(
            COMMON_FORM_KIND,
            ibcmd_compiler_families::compiler::families::assets::SourceAssetRole::FormModule,
        )
        .unwrap();
    let body = &format!("{form}{}", route.suffix());
    let published = ibcmd_filedb::FileDb::open(&valid)
        .unwrap()
        .config_rows("CONFIG")
        .unwrap()
        .into_iter()
        .find(|row| row.file_name == *body)
        .unwrap();
    assert_eq!(published.binary, entries[body]);
    let invalid = ibcmd_module_blob::deflate_raw(br#"{4,{50},"",{0}}"#).unwrap();
    entries.insert(body.clone(), invalid.clone());
    let packed = write_format15_to_vec(&Format15Document::new(
        version,
        entries
            .into_iter()
            .map(|(key, bytes)| Format15Element::named(&key, Some(bytes)))
            .collect(),
    ))
    .unwrap();
    let damaged = dir.join("invalid-form.cf");
    fs::write(&damaged, packed).unwrap();
    let result = create(&db, &damaged, &report);
    assert!(!result.status.success(), "damaged CommonForm was applied");
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(
        value["create"]["database_created"],
        true,
        "{value}\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(value["apply"]["ok"], false);
    let mut file = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert!(file.config_rows("CONFIG").unwrap().is_empty());
    let staged = file.config_rows("CONFIGSAVE").unwrap();
    assert!(!staged.is_empty());
    assert!(
        staged
            .iter()
            .any(|row| &row.file_name == body && row.binary == invalid)
    );
    assert!(ibcmd_filedb::backup_file(&db).exists());
}

#[test]
fn the_export_reproduces_the_platforms_export_of_the_file() {
    let dir = scratch("export");
    let db = infobase(&dir, "tiny");
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &[]);
    // The data file is read, never written.
    assert!(!ibcmd_filedb::backup_file(&db).exists());
}

#[cfg(unix)]
#[test]
fn an_import_into_an_empty_infobase_stages_the_whole_tree() {
    let dir = scratch("import-empty");
    let db = infobase(&dir, "empty");
    let output = import(&db, &fixtures().join("tiny-xml"));
    ok(&output);
    assert!(
        ibcmd_filedb::backup_file(&db).is_file(),
        "the original is kept"
    );
    let mut staged = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert!(
        staged.config_rows("CONFIG").unwrap().is_empty(),
        "CONFIG is the apply's"
    );
    let rows = staged.config_rows("CONFIGSAVE").unwrap();
    for service in ["root", "version", "versions", "deleted"] {
        assert!(rows.iter().any(|row| row.file_name == service), "{service}");
    }
    assert_eq!(staged.verify_index("CONFIGSAVE").unwrap(), rows.len());
    drop(staged);
    // The export publishes a completed stage: the tree comes back, but for
    // the generation ids of ConfigDumpInfo.xml, which every import renews.
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}

#[cfg(unix)]
#[test]
fn formatted_empty_synonym_round_trips_through_fresh_import_and_bootstrap() {
    let dir = scratch("empty-synonym");
    let db = infobase(&dir, "empty");
    let tree = dir.join("tree");
    for (path, bytes) in files(&fixtures().join("tiny-xml")) {
        let target = tree.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let root = tree.join("Configuration.xml");
    let original = fs::read_to_string(&root).unwrap();
    let input = original.replacen(
        "<Synonym/>",
        "<Synonym>
                <v8:item>
                    <v8:lang>ru</v8:lang>
                    <v8:content/>
                </v8:item>
            </Synonym>",
        1,
    );
    assert_ne!(input, original);
    fs::write(root, input).unwrap();

    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        cmd.env("IBCMD_RS_STAGE_VERIFY", "1");
        cmd
    };
    ok(&command()
        .args(["infobase", "config", "import"])
        .arg(db_path(&db))
        .arg(&tree)
        .output()
        .unwrap());
    let file_out = dir.join("file-export");
    ok(&export(&db, &file_out));

    let cf = dir.join("built.cf");
    let cf_out = dir.join("cf-export");
    for (operation, source, output) in [("bootstrap", &tree, &cf), ("export", &cf, &cf_out)] {
        ok(&command()
            .args(["cf", operation, "--platform", "8.5.1.1150"])
            .arg(source)
            .arg(output)
            .output()
            .unwrap());
    }
    for out in [file_out, cf_out] {
        let xml = fs::read_to_string(out.join("Configuration.xml")).unwrap();
        assert!(xml.contains("<Synonym/>"), "{xml}");
    }
}

#[cfg(unix)]
#[test]
fn an_import_onto_the_same_configuration_loads_the_edit() {
    let dir = scratch("import-patch");
    let db = infobase(&dir, "tiny");
    let tree = dir.join("tree");
    for (path, bytes) in files(&fixtures().join("tiny-xml")) {
        let target = tree.join(&path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let module = tree.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
    let text = fs::read(&module).unwrap();
    let edited = String::from_utf8(text)
        .unwrap()
        .replace("Возврат 42;", "Возврат 43;");
    fs::write(&module, edited).unwrap();

    let output = import(&db, &tree);
    ok(&output);
    let report = String::from_utf8_lossy(&output.stdout).to_string()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(!report.contains("panicked"), "{report}");
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&tree, &out, &["ConfigDumpInfo.xml"]);
}

#[cfg(unix)]
#[test]
fn a_russian_infobase_is_imported_with_its_collation() {
    let dir = scratch("import-ru");
    let db = infobase(&dir, "ru-empty");
    ok(&import(&db, &fixtures().join("tiny-xml")));
    let mut staged = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert_eq!(staged.locale(), "ru_RU");
    staged.verify_index("CONFIGSAVE").unwrap();
    drop(staged);
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}

#[test]
fn an_infobase_in_an_unmeasured_locale_is_not_imported() {
    let dir = scratch("import-de");
    let db = infobase(&dir, "de-empty");
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let output = import(&db, &fixtures().join("tiny-xml"));
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    #[cfg(any(unix, windows))]
    assert!(stderr.contains("de_DE"), "{stderr}");
    #[cfg(not(any(unix, windows)))]
    assert!(stderr.contains("not supported on this OS"), "{stderr}");
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read_dir(&db).unwrap().count(), 1);
    // Reading it is the crate's test (`native_files.rs`): this infobase holds
    // no configuration, which the export does not publish for any storage.
}

#[test]
fn broken_files_fail_closed() {
    let dir = scratch("broken");
    let db = infobase(&dir, "tiny");
    let data = db.join("1Cv8.1CD");
    let whole = fs::read(&data).unwrap();
    for (tag, bytes) in [
        ("truncated", whole[..whole.len() / 3].to_vec()),
        ("not-a-1cd", b"PK\x03\x04 not an infobase".to_vec()),
        ("huge-object", {
            // The root object's length (page 2, offset 16) far past the file:
            // refused, not allocated (an allocation that size aborts).
            let mut bytes = whole.clone();
            bytes[2 * 8192 + 16..2 * 8192 + 24]
                .copy_from_slice(&0xFFFF_FFFF_FFFF_FF00u64.to_le_bytes());
            bytes
        }),
    ] {
        fs::write(&data, &bytes).unwrap();
        let out = dir.join(format!("xml-{tag}"));
        let output = export(&db, &out);
        assert!(!output.status.success(), "{tag}: the export succeeded");
        assert!(output.status.code().is_some(), "{tag}: killed by a signal");
        assert_ne!(output.status.code(), Some(134), "{tag}: aborted");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("panicked"), "{tag}: {stderr}");
        let output = import(&db, &fixtures().join("tiny-xml"));
        assert!(!output.status.success(), "{tag}: the import succeeded");
        assert_eq!(
            fs::read(&data).unwrap(),
            bytes,
            "{tag}: the file was changed"
        );
        assert!(!ibcmd_filedb::backup_file(&db).exists(), "{tag}");
    }
    // No infobase in the directory at all.
    let output = export(&dir.join("absent"), &dir.join("xml-absent"));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("1Cv8.1CD"));
}

/// `files` with every uuid but the fixed class ids masked: the platform
/// makes up a new configuration for an empty `Config` at each export, with
/// fresh uuids (two exports of one empty infobase differ only in them).
fn masked(root: &Path) -> BTreeMap<String, String> {
    let mask = |mut text: String| {
        for prefix in ["uuid=\"", "<xr:ObjectId>"] {
            let mut from = 0;
            while let Some(at) = text[from..].find(prefix) {
                let start = from + at + prefix.len();
                if text
                    .get(start..start + 36)
                    .is_some_and(|id| id.len() == 36 && id.matches('-').count() == 4)
                {
                    text.replace_range(start..start + 36, "U");
                }
                from = start;
            }
        }
        text
    };
    files(root)
        .into_iter()
        .map(|(path, bytes)| (path, mask(String::from_utf8(bytes).unwrap())))
        .collect()
}

fn export_empty(platform: &str, language: &str) -> (Scratch, PathBuf) {
    let dir = scratch(&format!("export-empty-{platform}-{language}"));
    let db = infobase(&dir, "empty");
    let out = dir.join("xml");
    let mut arg = std::ffi::OsString::from("--platform=");
    arg.push(platform);
    ok(&Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("IBCMD_RS_LANGUAGE", language)
        .args(["infobase", "config", "export"])
        .arg(db_path(&db))
        .arg(arg)
        .arg(&out)
        .output()
        .unwrap());
    (dir, out)
}

#[test]
fn an_infobase_without_a_configuration_exports_the_default_one() {
    // `empty-xml-*`: the platform's export of an empty infobase (8.5.1.1529
    // ibcmd, 8.3.27.2214 Designer), interface language Russian (#469).
    for (platform, expected) in [("8.3.27", "empty-xml-8.3.27"), ("8.5.1", "empty-xml-8.5.1")] {
        let (_dir, out) = export_empty(platform, "ru");
        assert_eq!(
            masked(&fixtures().join(expected)),
            masked(&out),
            "{platform}"
        );
    }
    // An English interface (8.5.1.1150 on Linux): `tiny-source` is that
    // export with one common module added.
    let (_dir, out) = export_empty("8.5.1", "en");
    let mut expected = masked(&fixtures().join("tiny-source"));
    expected.retain(|path, _| !path.starts_with("CommonModules"));
    let configuration = expected.get_mut("Configuration.xml").unwrap();
    *configuration = configuration.replace(
        "\t\t\t<CommonModule>ФайловаяБазаПроверка</CommonModule>\r\n",
        "",
    );
    let mut actual = masked(&out);
    actual.remove("ConfigDumpInfo.xml");
    assert_eq!(expected, actual);
}

#[test]
fn empty_configuration_uses_the_selected_1c_language_context() {
    let dir = scratch("export-empty-language-context");
    let db = infobase(&dir, "empty");
    let conf = dir.join("conf.cfg");
    for platform in ["8.3.27", "8.5.1"] {
        let (_ru, ru) = export_empty(platform, "ru");
        let (_en, en) = export_empty(platform, "en");
        for (case, settings, locale, explicit, expected) in [
            (
                "ru",
                "\u{feff}OtherKey=x\r\nSystemLanguage=RU\r\n",
                "en_US.UTF-8",
                None,
                &ru,
            ),
            ("en", " SystemLanguage = EN\n", "ru_RU.UTF-8", None, &en),
            (
                "override",
                "SystemLanguage=RU\n",
                "ru_RU.UTF-8",
                Some("en"),
                &en,
            ),
        ] {
            fs::write(&conf, settings).unwrap();
            let out = dir.join(format!("{platform}-{case}"));
            let mut command = empty_export_with_context(&db, &out, platform, &conf, locale);
            if let Some(value) = explicit {
                command.env("IBCMD_RS_LANGUAGE", value);
            }
            ok(&command.output().unwrap());
            assert_eq!(masked(expected), masked(&out), "{platform} {case}");
        }
    }

    #[cfg(not(windows))]
    for (case, settings, locale, language) in [
        ("system", "SystemLanguage=System\n", "ru_RU.UTF-8", "ru"),
        ("absent", "OtherKey=x\n", "en_US.UTF-8", "en"),
    ] {
        fs::write(&conf, settings).unwrap();
        let out = dir.join(case);
        ok(
            &empty_export_with_context(&db, &out, "8.5.1", &conf, locale)
                .output()
                .unwrap(),
        );
        let (_expected_dir, expected) = export_empty("8.5.1", language);
        assert_eq!(masked(&expected), masked(&out), "{case}");
    }
}

#[test]
fn an_invalid_empty_configuration_language_context_fails_before_output() {
    let dir = scratch("export-empty-bad-language-context");
    let db = infobase(&dir, "empty");
    let conf = dir.join("conf.cfg");
    for (case, settings) in [
        ("missing", None),
        ("duplicate", Some("SystemLanguage=ru\nSystemLanguage=en\n")),
        ("unsupported", Some("SystemLanguage=de\n")),
    ] {
        if let Some(settings) = settings {
            fs::write(&conf, settings).unwrap();
        }
        let out = dir.join(case);
        let result = empty_export_with_context(&db, &out, "8.5.1", &conf, "en_US.UTF-8")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{case}");
        assert!(stderr.contains("conf.cfg"), "{case}: {stderr}");
        assert!(files(&out).is_empty(), "{case}");
    }
}

#[test]
fn an_invalid_empty_configuration_language_context_preserves_overwritten_files() {
    let dir = scratch("export-empty-language-overwrite");
    let conf = dir.join("absent.cfg");
    let out = dir.join("out");
    fs::create_dir(&out).unwrap();
    let sentinel = out.join("existing.txt");
    fs::write(&sentinel, b"existing output").unwrap();

    for (fixture, succeeds) in [("empty", false), ("tiny", true)] {
        let db = infobase(&dir, fixture);
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env_remove("IBCMD_RS_LANGUAGE")
            .env("IBCMD_RS_1C_CONF", &conf)
            .args([
                "mssql-dump-config",
                "--main-configuration",
                "--source-version=2.21",
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--overwrite",
                "--file-infobase",
            ])
            .arg(&db)
            .arg("--output-dir")
            .arg(&out)
            .output()
            .unwrap();
        if succeeds {
            ok(&result);
            assert!(!sentinel.exists());
            assert!(out.join("Configuration.xml").is_file());
        } else {
            assert!(!result.status.success());
            assert!(String::from_utf8_lossy(&result.stderr).contains("absent.cfg"));
            assert_eq!(
                files(&out),
                BTreeMap::from([("existing.txt".to_owned(), b"existing output".to_vec())])
            );
        }
    }
}

fn empty_export_with_context(
    db: &Path,
    output: &Path,
    platform: &str,
    config: &Path,
    locale: &str,
) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .env_remove("IBCMD_RS_LANGUAGE")
        .env("IBCMD_RS_1C_CONF", config)
        .env("LC_ALL", locale)
        .env("LANG", locale)
        .args(["infobase", "config", "export"])
        .arg(db_path(db))
        .arg(format!("--platform={platform}"))
        .arg(output);
    command
}

#[test]
fn empty_configuration_supports_base_and_sync_exports() {
    let (_base_dir, base_out) = export_empty("8.5.1", "en");
    let base = base_out.join("ConfigDumpInfo.xml");
    for (tag, use_base, sync) in [
        ("base", true, false),
        ("sync", false, true),
        ("base-sync", true, true),
    ] {
        let dir = scratch(&format!("empty-{tag}"));
        let db = infobase(&dir, "empty");
        let out = dir.join("xml");
        if sync {
            fs::create_dir_all(out.join("Catalogs")).unwrap();
            fs::copy(&base, out.join("ConfigDumpInfo.xml")).unwrap();
            fs::write(out.join("Catalogs/Stale.xml"), "obsolete").unwrap();
            fs::write(out.join("notes.txt"), "keep me").unwrap();
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        // Native infobase export has a distinct no-op protocol. The custom
        // source exporter retains independent --base/--sync composition.
        command
            .env("IBCMD_RS_LANGUAGE", "en")
            .args([
                "mssql-dump-config",
                "--main-configuration",
                "--source-version=2.21",
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--file-infobase",
            ])
            .arg(&db)
            .arg("--output-dir")
            .arg(&out);
        if use_base {
            command.arg("--base").arg(&base);
        }
        if sync {
            command.arg("--sync");
        }
        ok(&command.output().unwrap());
        let mut actual = masked(&out);
        // The custom CLI additionally emits its diagnostic manifest; compare
        // every configuration file against the native default XML as before.
        assert!(actual.remove("manifest.json").is_some());
        if sync {
            assert_eq!(actual.remove("notes.txt").as_deref(), Some("keep me"));
            assert_eq!(
                actual.remove("Catalogs/Stale.xml").as_deref(),
                Some("obsolete")
            );
        }
        assert_eq!(masked(&base_out), actual, "{tag}");
    }
}

#[test]
fn an_empty_row_folder_exports_the_same_native_default_as_an_empty_infobase() {
    for (platform, version, language) in [
        ("8.3.27", "2.20", "ru"),
        ("8.5.1", "2.21", "ru"),
        ("8.5.1", "2.21", "en"),
    ] {
        let (_file_dir, file_export) = export_empty(platform, language);
        let dir = scratch(&format!("empty-rows-{version}-{language}"));
        let rows = dir.join("rows");
        let out = dir.join("xml");
        fs::create_dir(&rows).unwrap();
        let run = |out: &Path| {
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .env("IBCMD_RS_LANGUAGE", language)
                .env("LANG", "en_US.UTF-8")
                .env("LC_ALL", "en_US.UTF-8")
                .args([
                    "mssql-dump-config",
                    "--source-version",
                    version,
                    "--rows-dir",
                ])
                .arg(&rows)
                .args([
                    "--extract-metadata-xml",
                    "--extract-module-text",
                    "--no-binary-rows",
                    "-o",
                ])
                .arg(out)
                .output()
                .unwrap()
        };
        ok(&run(&out));
        let mut actual = masked(&out);
        let manifest: serde_json::Value =
            serde_json::from_str(&actual.remove("manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["tables"].as_array().unwrap().len(), 1);
        assert_eq!(manifest["tables"][0]["rows"], serde_json::json!([]));
        assert_eq!(manifest["source_assets"]["status"], "complete");
        assert_eq!(manifest["source_assets"]["expected"], 0);
        assert_eq!(actual, masked(&file_export), "{version}/{language}");
        assert_eq!(files(&out).len(), 4); // Three source files plus the dump's diagnostic manifest.
        // Unknown files do not turn a malformed snapshot into an empty Config.
        fs::write(rows.join("unrecognized.bin"), b"not a stored row").unwrap();
        let bad = dir.join("bad");
        assert!(!run(&bad).status.success());
        assert!(!bad.join("Configuration.xml").exists());
    }
}

#[test]
fn empty_configuration_has_complete_zero_inventories() {
    let dir = scratch("empty-completeness");
    let db = infobase(&dir, "empty");
    let out = dir.join("xml");
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("IBCMD_RS_LANGUAGE", "en")
        .args([
            "mssql-dump-config",
            "--main-configuration",
            "--extract-metadata-xml",
            "--extract-module-text",
            "--no-binary-rows",
            "--require-complete-source-assets",
            "--require-complete-root-metadata",
            "--platform=8.5.1",
        ])
        .arg("--file-infobase")
        .arg(&db)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    ok(&output);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let assets = &report["source_assets"];
    assert_eq!(assets["scope"], "full");
    assert_eq!(assets["status"], "complete");
    assert_eq!(assets["candidate_set_complete"], true);
    assert_eq!(assets["expected"], 0);
    assert!(out.join("Configuration.xml").is_file());
}

fn rows_export_with_context(rows: &Path, out: &Path, version: &str, conf: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .env_remove("IBCMD_RS_LANGUAGE")
        .env("IBCMD_RS_1C_CONF", conf)
        .args([
            "mssql-dump-config",
            "--extract-metadata-xml",
            "--extract-module-text",
            "--no-binary-rows",
            "--source-version",
            version,
            "--rows-dir",
        ])
        .arg(rows)
        .arg("--output-dir")
        .arg(out);
    command
}

#[test]
fn empty_rows_use_selected_language_context_before_os_fallback() {
    for (platform, version) in [("8.3.27", "2.20"), ("8.5.1", "2.21")] {
        for (language, locale) in [("ru", "en_US.UTF-8"), ("en", "ru_RU.UTF-8")] {
            let dir = scratch("rows-language-context");
            let rows = dir.join("rows");
            fs::create_dir(&rows).unwrap();
            let conf = dir.join("conf.cfg");
            fs::write(&conf, format!("SystemLanguage={language}\n")).unwrap();
            let out = dir.join("xml");
            ok(&rows_export_with_context(&rows, &out, version, &conf)
                .env("LANG", locale)
                .env("LC_ALL", locale)
                .output()
                .unwrap());
            let mut actual = masked(&out);
            let manifest: serde_json::Value =
                serde_json::from_str(&actual.remove("manifest.json").unwrap()).unwrap();
            assert_eq!(manifest["tables"].as_array().unwrap().len(), 1);
            assert_eq!(manifest["tables"][0]["rows"], serde_json::json!([]));
            assert_eq!(manifest["source_assets"]["status"], "complete");
            assert_eq!(manifest["source_assets"]["expected"], 0);
            let (_reference, expected) = export_empty(platform, language);
            assert_eq!(actual, masked(&expected), "{version}/{language}");
        }
    }
}

#[test]
fn invalid_rows_language_context_preserves_the_whole_overwritten_tree() {
    for version in ["2.20", "2.21"] {
        let dir = scratch("rows-language-refusal");
        let rows = dir.join("rows");
        fs::create_dir(&rows).unwrap();
        let conf = dir.join("conf.cfg");
        let out = dir.join("xml");
        fs::create_dir_all(out.join("nested")).unwrap();
        fs::write(out.join("existing.txt"), b"existing output").unwrap();
        fs::write(out.join("nested/data.bin"), [0, 255, 17]).unwrap();
        let before = files(&out);
        for settings in [
            None,
            Some("SystemLanguage=ru\nSystemLanguage=en\n"),
            Some("SystemLanguage=de\n"),
        ] {
            if let Some(settings) = settings {
                fs::write(&conf, settings).unwrap();
            }
            let result = rows_export_with_context(&rows, &out, version, &conf)
                .arg("--overwrite")
                .output()
                .unwrap();
            assert!(!result.status.success());
            assert!(String::from_utf8_lossy(&result.stderr).contains("conf.cfg"));
            assert_eq!(files(&out), before, "{version}/{settings:?}");
        }
        fs::remove_file(&conf).unwrap();
        let platform = if version == "2.20" { "8.3.27" } else { "8.5.1" };
        for language in ["ru", "en"] {
            let overridden = dir.join(language);
            ok(
                &rows_export_with_context(&rows, &overridden, version, &conf)
                    .env("IBCMD_RS_LANGUAGE", language)
                    .output()
                    .unwrap(),
            );
            let mut actual = masked(&overridden);
            assert!(actual.remove("manifest.json").is_some());
            let (_reference, expected) = export_empty(platform, language);
            assert_eq!(actual, masked(&expected), "{version}/{language}");
        }
    }
}

#[test]
fn nonempty_and_completed_file_states_ignore_default_language_context() {
    for name in ["tiny", "empty"] {
        let dir = scratch("stored-language-context");
        let db = infobase(&dir, name);
        if name == "empty" {
            ok(&import(&db, &fixtures().join("tiny-xml")));
        }
        let out = dir.join("xml");
        ok(&Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env_remove("IBCMD_RS_LANGUAGE")
            .env("IBCMD_RS_1C_CONF", dir.join("absent.cfg"))
            .args(["infobase", "config", "export", "--platform=8.5.1"])
            .arg(db_path(&db))
            .arg(&out)
            .output()
            .unwrap());
        let ignored = if name == "empty" {
            &["ConfigDumpInfo.xml"][..]
        } else {
            &[][..]
        };
        assert_same_tree(&fixtures().join("tiny-xml"), &out, ignored);
    }
}

fn save(db: &Path, cf: &Path, database_configuration: bool) -> Output {
    let mut args: Vec<&std::ffi::OsStr> =
        vec!["infobase".as_ref(), "config".as_ref(), "save".as_ref()];
    let path = db_path(db);
    args.push(&path);
    if database_configuration {
        args.push("--db".as_ref());
    }
    args.push(cf.as_os_str());
    run(&args)
}

#[test]
fn a_file_infobase_is_saved_as_a_cf_of_its_configuration() {
    // #352: the .cf holds the rows the file stores; its export is the
    // platform's export of the file (`tiny-xml`).
    let dir = scratch("save");
    let db = infobase(&dir, "tiny");
    for database_configuration in [false, true] {
        let cf = dir.join(format!("saved-{database_configuration}.cf"));
        fs::write(&cf, b"previous saved output").unwrap();
        let output = save(&db, &cf, database_configuration);
        ok(&output);
        assert_eq!(
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            [
                "[INFO] Сохранение конфигурации в файл...",
                &format!(
                    "[INFO] Сохранение конфигурации в файл успешно завершено: {}",
                    cf.display()
                ),
            ]
        );
        let out = dir.join(format!("xml-{database_configuration}"));
        ok(&run(&[
            "cf".as_ref(),
            "export".as_ref(),
            cf.as_os_str(),
            out.as_os_str(),
            "--platform".as_ref(),
            "8.5.1".as_ref(),
        ]));
        assert_same_tree(&fixtures().join("tiny-xml"), &out, &[]);
    }
    assert!(!ibcmd_filedb::backup_file(&db).exists());
}

#[test]
fn a_completed_file_stage_is_saved_with_its_deleted_row() {
    let dir = scratch("save-completed-stage");
    for name in ["empty", "tiny"] {
        let db = infobase(&dir, name);
        ok(&import(&db, &fixtures().join("tiny-xml")));
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let cf = dir.join(format!("staged-{name}.cf"));
        ok(&save(&db, &cf, false));
        let archive = ibcmd_cf::archive::decode_packed_archive(
            fs::File::open(&cf).unwrap(),
            ibcmd_core::limits::ResourceLimits::for_input_bytes(fs::metadata(&cf).unwrap().len()),
            ibcmd_core::artifact::StorageProfileId::parse("storage:test").unwrap(),
        )
        .unwrap();
        let (_, _, entries) = archive.into_parts();
        let entries: BTreeMap<_, _> = entries
            .into_iter()
            .map(|entry| entry.into_parts())
            .collect();
        let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
        for row in source.config_rows("CONFIGSAVE").unwrap() {
            assert_eq!(
                entries.get(&row.file_name),
                Some(&row.binary),
                "{}",
                row.file_name
            );
        }
        drop(source);
        let out = dir.join(format!("xml-staged-{name}"));
        ok(&run(&[
            "cf".as_ref(),
            "export".as_ref(),
            cf.as_os_str(),
            out.as_os_str(),
            "--platform".as_ref(),
            "8.5.1".as_ref(),
        ]));
        assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    }
}

#[test]
fn saving_a_file_infobase_refuses_unfinished_stored_config() {
    let dir = scratch("save-unfinished-config");
    for completed_stage in [false, true] {
        let db = infobase(&dir.join(format!("stage-{completed_stage}")), "tiny");
        if completed_stage {
            ok(&import(&db, &fixtures().join("tiny-xml")));
            // This disposable fixture is deliberately rewritten below.
            fs::remove_file(ibcmd_filedb::backup_file(&db)).unwrap();
        }
        let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
        let mut rows = source.config_rows("CONFIG").unwrap();
        drop(source);
        let mut unfinished = rows[0].clone();
        unfinished.file_name = "deleted".to_string();
        rows.push(unfinished);
        ibcmd_filedb::replace_config_table(&db, "CONFIG", &rows).unwrap();
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        for database_configuration in [false, true] {
            let cf = dir.join(format!(
                "unfinished-{completed_stage}-{database_configuration}.cf"
            ));
            let output = save(&db, &cf, database_configuration);
            assert!(!output.status.success());
            assert!(String::from_utf8_lossy(&output.stderr).contains("deleted"));
            assert!(!cf.exists());
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
        }
    }
}

#[test]
fn saving_a_file_infobase_refuses_the_source_file_and_its_aliases() {
    let dir = scratch("save-source-identity");
    let db = infobase(&dir, "tiny");
    let data = db.join("1Cv8.1CD");
    let before = fs::read(&data).unwrap();
    let alias = dir.join("hard-link.cf");
    fs::hard_link(&data, &alias).unwrap();
    let destinations = vec![data.clone(), alias.clone()];
    #[cfg(unix)]
    let destinations = {
        let mut destinations = destinations;
        let symlink = dir.join("symlink.cf");
        std::os::unix::fs::symlink(&data, &symlink).unwrap();
        destinations.push(symlink);
        destinations
    };
    for source in [&db, &data] {
        for destination in &destinations {
            for database_configuration in [false, true] {
                let output = save(source, destination, database_configuration);
                assert!(
                    !output.status.success(),
                    "source was accepted as output: {destination:?}"
                );
                assert!(String::from_utf8_lossy(&output.stderr).contains("source infobase"));
                assert_eq!(fs::read(&data).unwrap(), before);
                assert_eq!(fs::read(&alias).unwrap(), before);
            }
        }
    }
    assert!(!ibcmd_filedb::backup_file(&db).exists());
}

#[test]
fn an_exact_build_named_for_the_export_spells_its_own_defaults() {
    // 8.5.1.1529 writes `ButtonImportance` `Main` on a default button whose
    // record names no importance of its own; the release 8.5.1 keeps the
    // oldest build's spelling (`default-button-xml`).
    let dir = scratch("exact-build");
    let db = infobase(&dir, "default-button");
    let out = dir.join("xml");
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(&db),
        "--platform=8.5.1.1529".as_ref(),
        out.as_os_str(),
    ]));
    assert_same_tree(&fixtures().join("default-button-xml"), &out, &[]);
}

#[test]
fn an_exact_build_from_settings_spells_its_own_defaults() {
    let dir = scratch("exact-build-settings");
    let db = infobase(&dir, "default-button");
    let out = dir.join("xml");
    let settings = dir.join("settings.json");
    fs::write(&settings, r#"{"platform-version":"8.5.1.1529"}"#).unwrap();
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(&db),
        "--settings".as_ref(),
        settings.as_os_str(),
        out.as_os_str(),
    ]));
    assert_same_tree(&fixtures().join("default-button-xml"), &out, &[]);
}

#[test]
fn an_unknown_settings_build_is_refused_before_export() {
    let dir = scratch("unknown-build-settings");
    let db = infobase(&dir, "default-button");
    let out = dir.join("xml");
    let settings = dir.join("settings.json");
    fs::write(&settings, r#"{"platform-version":"8.5.1.9999"}"#).unwrap();
    let output = run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(&db),
        "--source-version=2.21".as_ref(),
        "--settings".as_ref(),
        settings.as_os_str(),
        out.as_os_str(),
    ]);
    assert!(!output.status.success());
    assert!(!out.exists());
}

#[test]
fn a_cf_loaded_into_a_file_infobase_is_staged_whole() {
    // #353: the .cf's elements staged in CONFIGSAVE as they are; the export
    // publishes the stage, which is `tiny-source` (the versions of
    // `ConfigDumpInfo.xml` are those of the infobase the file was saved of).
    let dir = scratch("load-cf");
    let db = infobase(&dir, "empty");
    let report = dir.join("report.json");
    let mut report_arg = std::ffi::OsString::from("--report=");
    report_arg.push(&report);
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "load".as_ref(),
        &db_path(&db),
        &report_arg,
        fixtures().join("tiny.cf").as_os_str(),
    ]));
    assert!(ibcmd_filedb::backup_file(&db).is_file());
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let text = report.to_string();
    assert!(text.contains("\"format\":\"cf\""), "{text}");
    assert!(
        text.contains("\"operation\":\"infobase config load\""),
        "{text}"
    );
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}

/// The ordinary database command cannot discover a native platform or use
/// the user's configured default target during these regressions.
fn cf_source_command(case: &Path, args: &[std::ffi::OsString]) -> Output {
    let settings = case.join("empty.toml");
    fs::write(&settings, b"").unwrap();
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .current_dir(case)
        .env("PATH", "")
        .env("IBCMD_RS_CONFIG", settings)
        .env_remove("IBCMD_RS_PLATFORM")
        .args(args)
        .output()
        .unwrap()
}

fn packed_cf_rows(path: &Path) -> (u32, BTreeMap<String, Vec<u8>>) {
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    let source = fs::File::open(path).unwrap();
    let limits = ResourceLimits::for_input_bytes(source.metadata().unwrap().len());
    let archive = decode_packed_archive(
        source,
        limits,
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    let (metadata, _, entries) = archive.into_parts();
    (
        metadata.storage_version(),
        entries
            .into_iter()
            .map(|entry| entry.into_parts())
            .collect(),
    )
}

fn load_cf_without_native(case: &Path, db: &Path, cf: &Path, platform: &str) -> Output {
    cf_source_command(
        case,
        &[
            "infobase".into(),
            "config".into(),
            "load".into(),
            db_path(db),
            format!("--platform={platform}").into(),
            cf.as_os_str().to_owned(),
        ],
    )
}

#[test]
fn staged_8327_forms_match_native_854_without_resaving() {
    use crate::coverage_corpus::{assert_legacy_forms_854, decode_base64, read_tree};

    let case = scratch("legacy-forms-854");
    let cf = case.join("source.cf");
    let set = fixtures().join("../1c-fixtures/coverage/8.3.27.2214/corpus-managed-forms");
    fs::write(
        &cf,
        decode_base64(&fs::read(set.join("configuration.cf.b64")).unwrap()),
    )
    .unwrap();
    let db = infobase(&case, "empty");
    ok(&load_cf_without_native(&case, &db, &cf, "8.3.27.2214"));
    let out = case.join("export");
    ok(&cf_source_command(
        &case,
        &[
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(&db),
            "--platform=8.5.4.2145".into(),
            out.as_os_str().to_owned(),
        ],
    ));
    assert_legacy_forms_854(&read_tree(&out));
}

#[test]
fn ordinary_cf_load_stages_the_one_uncounted_body_in_pinned_form_archives() {
    use crate::coverage_corpus::{decode_base64, read_tree};
    use ibcmd_restructure::{
        brace::NIL_UUID,
        configuration_service::{inflate_complete_row, parse_versions_plain},
    };

    for (build, corpus) in [
        ("8.3.27.2214", "corpus-managed-forms"),
        ("8.3.27.2214", "corpus-owned-observed-scalars"),
        ("8.5.1.1529", "corpus-form-observed-scalars"),
        ("8.5.1.1529", "corpus-owned-observed-scalars"),
    ] {
        let set = fixtures()
            .join("../1c-fixtures/coverage")
            .join(build)
            .join(corpus);
        let case = scratch("cf-one-uncounted-body");
        let cf = case.join("source.cf");
        fs::write(
            &cf,
            decode_base64(&fs::read(set.join("configuration.cf.b64")).unwrap()),
        )
        .unwrap();
        let (_, archive) = packed_cf_rows(&cf);
        let db = infobase(&case, "empty");
        ok(&load_cf_without_native(&case, &db, &cf, build));
        let rows = ibcmd_filedb::FileDb::open(&db)
            .unwrap()
            .config_rows("CONFIGSAVE")
            .unwrap();
        let converted = rows.iter().find(|row| row.file_name == "versions").unwrap();
        let converted =
            parse_versions_plain(&inflate_complete_row(&converted.binary).unwrap()).unwrap();
        converted
            .validate_exact_inventory(&archive.keys().cloned().collect())
            .unwrap();
        let mut uncounted = Vec::new();
        for (name, bytes) in &archive {
            if name == "versions" {
                continue;
            }
            let row = rows.iter().find(|row| &row.file_name == name).unwrap();
            assert!(&row.binary == bytes, "{build}/{corpus}/{name}");
            if !matches!(name.as_str(), "root" | "version") && converted.entries[name] == NIL_UUID {
                uncounted.push(name);
            }
        }
        assert_eq!(uncounted.len(), 1);
        let owner = uncounted[0].strip_suffix(".0").unwrap();
        assert_ne!(converted.entries[owner], NIL_UUID);
        let out = case.join("export");
        ok(&cf_source_command(
            &case,
            &[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(&db),
                format!("--platform={build}").into(),
                out.as_os_str().to_owned(),
            ],
        ));
        let expected = read_tree(&set.join("native"));
        assert!(!expected.is_empty());
        assert!(read_tree(&out) == expected, "{build}/{corpus}");
    }
}

#[test]
fn ordinary_cf_load_expands_native_service_versions() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    let dir = scratch("native-cf-service-versions");
    let cf = fixtures().join("tiny.cf");
    let (_, archived) = packed_cf_rows(&cf);
    let original =
        parse_versions_plain(&inflate_complete_row(&archived["versions"]).unwrap()).unwrap();
    assert!(!original.entries.contains_key("versions"));
    let db = infobase(&dir, "empty");
    ok(&load_cf_without_native(&dir, &db, &cf, "8.5.1.1529"));
    let mut staged = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = staged.config_rows("CONFIGSAVE").unwrap();
    for (name, bytes) in &archived {
        let row = rows.iter().find(|row| &row.file_name == name).unwrap();
        if name != "versions" {
            assert_eq!(&row.binary, bytes);
        }
    }
    let versions = rows.iter().find(|row| row.file_name == "versions").unwrap();
    let converted = parse_versions_plain(&inflate_complete_row(&versions.binary).unwrap()).unwrap();
    converted
        .validate_exact_inventory(&archived.keys().cloned().collect())
        .unwrap();
    assert_eq!(converted.generation, original.generation);
    for (name, version) in &original.entries {
        assert_eq!(&converted.entries[name], version);
    }
    let nil = ibcmd_restructure::brace::NIL_UUID;
    assert_eq!(converted.entries["root"], nil);
    assert_eq!(converted.entries["version"], nil);
    assert_ne!(converted.entries["versions"], nil);
    assert_ne!(converted.entries["versions"], original.generation);
}

#[test]
fn ordinary_cf_load_roundtrips_retained_native_and_own_archives_on_both_profiles() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_versions_plain};
    let dir = scratch("cf-load-both-profiles");
    let inputs = [
        (
            "8.3.27.2214",
            fixtures().join("../external/config_compat/c10_e27/input.cf"),
        ),
        ("8.5.1.1529", fixtures().join("tiny.cf")),
    ];
    for (platform, native_cf) in inputs {
        let case = dir.join(platform);
        fs::create_dir(&case).unwrap();
        let reference = case.join("cf-export");
        ok(&cf_source_command(
            &case,
            &[
                "cf".into(),
                "export".into(),
                format!("--platform={platform}").into(),
                native_cf.as_os_str().to_owned(),
                reference.as_os_str().to_owned(),
            ],
        ));
        let native_input = fs::read(&native_cf).unwrap();
        let own_cf = case.join("own.cf");
        for (index, input) in [&native_cf, &own_cf].into_iter().enumerate() {
            let db = case.join(format!("db-{index}"));
            ok(&cf_source_command(
                &case,
                &[
                    "infobase".into(),
                    "create".into(),
                    "--create-database".into(),
                    db_path(&db),
                    format!("--platform={platform}").into(),
                ],
            ));
            let (_, archive) = packed_cf_rows(input);
            let input_before = fs::read(input).unwrap();
            ok(&load_cf_without_native(&case, &db, input, platform));
            let mut image = ibcmd_filedb::FileDb::open(&db).unwrap();
            let rows = image.config_rows("CONFIGSAVE").unwrap();
            for (name, bytes) in archive
                .iter()
                .filter(|(name, _)| name.as_str() != "deleted" && name.as_str() != "versions")
            {
                let row = rows.iter().find(|row| &row.file_name == name).unwrap();
                assert_eq!(&row.binary, bytes, "{platform}: {name}");
            }
            let stages: std::collections::BTreeSet<_> = rows
                .iter()
                .filter(|row| row.file_name != "deleted")
                .map(|row| row.file_name.clone())
                .collect();
            let expected_names: std::collections::BTreeSet<_> = archive
                .keys()
                .filter(|name| name.as_str() != "deleted")
                .cloned()
                .collect();
            assert_eq!(stages, expected_names);
            let versions = rows.iter().find(|row| row.file_name == "versions").unwrap();
            let version_map =
                parse_versions_plain(&inflate_complete_row(&versions.binary).unwrap()).unwrap();
            version_map
                .validate_exact_inventory(&expected_names)
                .unwrap();
            assert_ne!(
                version_map.entries["versions"],
                ibcmd_restructure::brace::NIL_UUID
            );
            drop(image);
            let output = case.join(format!("from-db-{index}"));
            ok(&cf_source_command(
                &case,
                &[
                    "infobase".into(),
                    "config".into(),
                    "export".into(),
                    db_path(&db),
                    format!("--platform={platform}").into(),
                    output.as_os_str().to_owned(),
                ],
            ));
            assert_same_tree(&reference, &output, &["ConfigDumpInfo.xml"]);
            assert_eq!(fs::read(input).unwrap(), input_before);
            if index == 0 {
                ok(&cf_source_command(
                    &case,
                    &[
                        "infobase".into(),
                        "config".into(),
                        "save".into(),
                        db_path(&db),
                        format!("--platform={platform}").into(),
                        own_cf.as_os_str().to_owned(),
                    ],
                ));
            }
        }
        assert_eq!(fs::read(&native_cf).unwrap(), native_input);
    }
}

#[test]
fn ordinary_cf_load_consumes_only_measured_native_archive_counter_and_rejects_unknowns() {
    use ibcmd_restructure::{
        brace::{Brace, NIL_UUID, parse_row_strict, serialize_row},
        configuration_service::{inflate_complete_row, parse_root_plain, parse_versions_plain},
    };
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    let dir = scratch("archive-counter-boundary");
    let db = infobase(&dir, "empty");
    let cf = fixtures().join("tiny.cf");
    let (archive_version, entries) = packed_cf_rows(&cf);
    let original_plain = inflate_complete_row(&entries["versions"]).unwrap();
    let original_versions = parse_versions_plain(&original_plain).unwrap();
    let tree = parse_row_strict(&original_plain).unwrap();
    let fields = tree.as_list().unwrap();
    let original_count: usize = fields[1].as_atom().unwrap().parse().unwrap();
    assert!(original_count > 2);
    let mut deficit = tree.clone();
    deficit.as_list_mut().unwrap()[1] = Brace::atom(original_count - 2);
    let pack = |bytes: &[u8]| ibcmd_module_blob::deflate_raw(bytes).unwrap();
    let build = |rows: &BTreeMap<String, Vec<u8>>| {
        write_format15_to_vec(&Format15Document::new(
            archive_version,
            rows.iter()
                .map(|(name, blob)| Format15Element::named(name, Some(blob.clone())))
                .collect(),
        ))
        .unwrap()
    };
    let mut native_deficit = entries.clone();
    native_deficit.insert("versions".into(), pack(&serialize_row(&deficit)));
    assert!(parse_versions_plain(&serialize_row(&deficit)).is_err());
    let deficit_cf = dir.join("measured-deficit.cf");
    fs::write(&deficit_cf, build(&native_deficit)).unwrap();
    ok(&load_cf_without_native(
        &dir,
        &db,
        &deficit_cf,
        "8.5.1.1529",
    ));
    let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = stored.config_rows("CONFIGSAVE").unwrap();
    let converted = rows.iter().find(|row| row.file_name == "versions").unwrap();
    let converted =
        parse_versions_plain(&inflate_complete_row(&converted.binary).unwrap()).unwrap();
    for (index, pair) in fields[4..].chunks_exact(2).enumerate() {
        let name = pair[0].as_str().unwrap().to_ascii_lowercase();
        let expected = if index + 1 < original_count - 2 {
            &original_versions.entries[&name]
        } else {
            NIL_UUID
        };
        assert_eq!(converted.entries[&name], expected, "{name}");
        let body = rows
            .iter()
            .find(|row| row.file_name.eq_ignore_ascii_case(&name))
            .unwrap();
        assert_eq!(body.binary, entries[&body.file_name]);
    }
    converted
        .validate_exact_inventory(&entries.keys().cloned().collect())
        .unwrap();
    drop(stored);
    let original_file = fs::read(db.join("1Cv8.1CD")).unwrap();
    let old_backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
    let root = parse_root_plain(&inflate_complete_row(&entries["root"]).unwrap()).unwrap();
    for fault in [
        "unknown-counter",
        "nil-generation",
        "missing-body",
        "case-collision",
        "non-main",
        "wrong-owner",
        "unknown-version",
        "version-owner-mismatch",
    ] {
        let mut corrupted = entries.clone();
        match fault {
            "unknown-counter" => {
                let mut wrong = tree.clone();
                wrong.as_list_mut().unwrap()[1] = Brace::atom(original_count - 1);
                corrupted.insert("versions".into(), pack(&serialize_row(&wrong)));
            }
            "nil-generation" => {
                let mut wrong = tree.clone();
                wrong.as_list_mut().unwrap()[3] = Brace::atom(NIL_UUID);
                corrupted.insert("versions".into(), pack(&serialize_row(&wrong)));
            }
            "missing-body" => {
                let name = fields[4..]
                    .chunks_exact(2)
                    .map(|pair| pair[0].as_str().unwrap())
                    .find(|name| !name.eq_ignore_ascii_case(&root.configuration_uuid))
                    .unwrap();
                assert!(corrupted.remove(name).is_some());
            }
            "case-collision" => {
                corrupted.insert("ROOT".into(), entries["root"].clone());
            }
            "non-main" => {
                corrupted.insert("configinfo".into(), pack(b"{}"));
            }
            "wrong-owner" => {
                corrupted.insert(
                    "root".into(),
                    pack(b"{2,6d1c2a0e-1cd0-4f00-9a00-000000000001,}"),
                );
            }
            "unknown-version" => {
                corrupted.insert("version".into(), pack(b"{{999,0,{80327,0}}}"));
            }
            "version-owner-mismatch" => {
                let mut version =
                    parse_row_strict(&inflate_complete_row(&entries["version"]).unwrap()).unwrap();
                let compatibility = &mut version.as_list_mut().unwrap()[0].as_list_mut().unwrap()
                    [2]
                .as_list_mut()
                .unwrap()[0];
                *compatibility = Brace::atom(if compatibility.as_atom() == Some("80327") {
                    80501
                } else {
                    80327
                });
                corrupted.insert("version".into(), pack(&serialize_row(&version)));
            }
            _ => unreachable!(),
        }
        let bad = dir.join(format!("{fault}.cf"));
        let bad_bytes = build(&corrupted);
        fs::write(&bad, &bad_bytes).unwrap();
        let refusal = load_cf_without_native(&dir, &db, &bad, "8.5.1.1529");
        assert!(!refusal.status.success(), "{fault}: {refusal:?}");
        assert_eq!(
            fs::read(db.join("1Cv8.1CD")).unwrap(),
            original_file,
            "{fault}"
        );
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            old_backup,
            "{fault}"
        );
        assert_eq!(fs::read(&bad).unwrap(), bad_bytes);
    }
}

#[test]
fn ordinary_cf_load_refuses_matched_unfinished_archive_rows_and_keeps_preimages() {
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    let dir = scratch("ordinary-cf-unfinished-markers");
    // The target already has a published configuration and a previous
    // prepared stage/backup. A matching versions entry is not proof of an
    // ordinary archive when the row is unfinished platform operation state.
    let db = infobase(&dir, "tiny");
    let archive = fixtures().join("tiny.cf");
    ok(&load_cf_without_native(&dir, &db, &archive, "8.5.1.1529"));
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
    let (version, entries) = packed_cf_rows(&archive);
    let write = |name: &str, rows: &BTreeMap<String, Vec<u8>>| {
        let path = dir.join(name);
        let bytes = write_format15_to_vec(&Format15Document::new(
            version,
            rows.iter()
                .map(|(name, data)| Format15Element::named(name, Some(data.clone())))
                .collect(),
        ))
        .unwrap();
        fs::write(&path, &bytes).unwrap();
        (path, bytes)
    };
    for marker in [
        "commit",
        "dynamicCommit",
        "dbStruFinal",
        "convertPhase",
        "erase_save",
        "6d1c2a0e-1cd0-4f00-9a00-000000000001.new",
        "DynamicallyUpdated",
        "x_dynupdate_x",
        "Deleted",
    ] {
        let mut changed = entries.clone();
        changed.insert(marker.into(), ibcmd_module_blob::deflate_raw(b"0").unwrap());
        let map = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
            &entries["versions"],
            &[marker.into()],
            false,
        )
        .unwrap();
        changed.insert("versions".into(), map.blob);
        let (bad, bytes) = write("bad.cf", &changed);
        let result = load_cf_without_native(&dir, &db, &bad, "8.5.1.1529");
        assert!(
            !result.status.success(),
            "matched unfinished archive {marker} was staged: {result:?}"
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before, "{marker}");
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            backup,
            "{marker}"
        );
        assert_eq!(fs::read(&bad).unwrap(), bytes);
    }
    // An archive with an otherwise complete map must not write a differently
    // spelled name onto the target's already-existing logical identity.
    let mut changed = entries.clone();
    let owner = "6d1c2a0e-1cd0-4f00-9a00-000000000001";
    let bytes = changed.remove(owner).unwrap();
    changed.insert(owner.to_ascii_uppercase(), bytes);
    let (bad, bytes) = write("case-alias.cf", &changed);
    let result = load_cf_without_native(&dir, &db, &bad, "8.5.1.1529");
    assert!(
        !result.status.success(),
        "cross-table case alias was staged"
    );
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
    assert_eq!(fs::read(&bad).unwrap(), bytes);
    // Canonical archived deleted is measured by config save; it is not a
    // metadata asset and must be replaced by a list for this destination.
    let mut canonical = entries;
    canonical.insert(
        "deleted".into(),
        ibcmd_module_blob::deflate_raw(b"1,\"absent-from-target\",0").unwrap(),
    );
    let (valid, _) = write("ordinary-with-deleted.cf", &canonical);
    ok(&load_cf_without_native(&dir, &db, &valid, "8.5.1.1529"));
    let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = stored.config_rows("CONFIGSAVE").unwrap();
    let deleted = rows.iter().find(|row| row.file_name == "deleted").unwrap();
    assert_eq!(
        ibcmd_restructure::configuration_service::inflate_complete_row(&deleted.binary).unwrap(),
        b"\xef\xbb\xbf0"
    );
}

#[test]
fn ordinary_cf_load_accepts_complete_high_compression_source() {
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    let dir = scratch("high-compression-cf-source");
    let cf = fixtures().join("tiny.cf");
    let (version, mut entries) = packed_cf_rows(&cf);
    let module_key = "6d1c2a0e-1cd0-4f00-9a00-000000000001.0";
    let text = format!("\u{feff}{}", "// source resource policy\r\n".repeat(90_000));
    let module = ibcmd_module_blob::pack_raw_deflated_blob_from_bytes(text.as_bytes()).unwrap();
    assert!(text.len() > module.blob.len() * 200);
    entries.insert(module_key.into(), module.blob);
    let versions = ibcmd_module_blob::patch_versions_blob_bytes(
        &entries["versions"],
        &[module_key.to_owned()],
        true,
    )
    .unwrap();
    entries.insert("versions".to_owned(), versions.blob);
    let build = |entries: &BTreeMap<String, Vec<u8>>| {
        write_format15_to_vec(&Format15Document::new(
            version,
            entries
                .iter()
                .map(|(name, bytes)| Format15Element::named(name, Some(bytes.clone())))
                .collect(),
        ))
        .unwrap()
    };
    let input = dir.join("source.cf");
    let source_bytes = build(&entries);
    fs::write(&input, &source_bytes).unwrap();
    let db = infobase(&dir, "empty");
    ok(&load_cf_without_native(&dir, &db, &cf, "8.5.1.1529"));
    let output = load_cf_without_native(&dir, &db, &input, "8.5.1.1529");
    ok(&output);
    let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = stored.config_rows("CONFIGSAVE").unwrap();
    for (name, expected) in &entries {
        let actual = rows.iter().find(|row| &row.file_name == name).unwrap();
        if name != "versions" {
            assert_eq!(&actual.binary, expected);
        }
    }
    let module = rows.iter().find(|row| row.file_name == module_key).unwrap();
    assert_eq!(
        ibcmd_module_blob::unpack_plain_text_module_body(&module.binary).unwrap(),
        text.as_bytes()
    );
    drop(stored);
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
    for trailing in [false, true] {
        let mut damaged = entries.clone();
        let last = damaged.get_mut("versions").unwrap();
        if trailing {
            last.push(0);
        } else {
            last.pop();
        }
        let bad = dir.join(format!("damaged-{trailing}.cf"));
        let bad_bytes = build(&damaged);
        fs::write(&bad, &bad_bytes).unwrap();
        let refusal = load_cf_without_native(&dir, &db, &bad, "8.5.1.1529");
        assert!(!refusal.status.success(), "{refusal:?}");
        assert!(
            String::from_utf8_lossy(&refusal.stderr).contains("element versions"),
            "{refusal:?}"
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
        assert_eq!(fs::read(&bad).unwrap(), bad_bytes);
        assert_eq!(fs::read(&input).unwrap(), source_bytes);
    }
}

#[test]
fn a_cf_with_an_archived_deleted_row_loads_with_its_own_list() {
    // A platform's `config save` of an unapplied import writes the stage's
    // `deleted` into the file; the load replaces it by the list for this
    // infobase instead of staging two `deleted` rows (review of #494).
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    use std::io::Write;
    let dir = scratch("load-cf-deleted");
    let source = fixtures().join("tiny.cf");
    let file = fs::File::open(&source).unwrap();
    let limits = ResourceLimits::for_input_bytes(file.metadata().unwrap().len());
    let archive = decode_packed_archive(
        file,
        limits,
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    let (_, _, entries) = archive.into_parts();
    let mut entries = entries
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect::<Vec<_>>();
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all("\u{feff}0".as_bytes()).unwrap();
    entries.push(("deleted".to_string(), encoder.finish().unwrap()));
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let document = Format15Document::new(
        entries.len() as u32,
        entries
            .iter()
            .map(|(name, bytes)| Format15Element::named(name, Some(bytes.clone())))
            .collect(),
    );
    let input = dir.join("archived.cf");
    fs::write(&input, write_format15_to_vec(&document).unwrap()).unwrap();
    let db = infobase(&dir, "empty");
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "load".as_ref(),
        &db_path(&db),
        input.as_os_str(),
    ]));
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}

#[test]
fn refused_catalog_creation_publishes_neither_active_nor_staged_configuration() {
    let dir = scratch("catalog-missing");
    let source = ordinary_first_source(&dir, true);
    let descriptor = source.join("Catalogs/CovTemplate.xml");
    let original = fs::read_to_string(&descriptor).unwrap();
    for (field, old) in [
        ("CodeLength", "9"),
        ("LevelCount", "2"),
        ("CheckUnique", "true"),
        ("Autonumbering", "true"),
    ] {
        let tag = format!("<{field}>{old}</{field}>");
        assert!(original.contains(&tag));
        for replacement in [String::new(), format!("<{field}/>")] {
            let db = dir.join(format!("{field}-{}", replacement.len()));
            fs::write(&descriptor, original.replace(&tag, &replacement)).unwrap();
            let refused = run_without_platform(&[
                "--telemetry".into(),
                "infobase".into(),
                "create".into(),
                db_path(&db),
                "--platform=8.5.1.1529".into(),
                "--locale=ru_RU".into(),
                "--apply".into(),
                format!("--import={}", source.display()).into(),
            ]);
            assert!(!refused.status.success());
            let diagnostic = String::from_utf8_lossy(&refused.stderr);
            assert!(diagnostic.contains(field), "{diagnostic}");
            // File creation precedes import. An empty shell must not hold
            // any part of the refused configuration, even as a pending stage.
            if db.join("1Cv8.1CD").exists() {
                let mut file = ibcmd_filedb::FileDb::open(&db).unwrap();
                for table in ["CONFIG", "CONFIGSAVE"] {
                    assert!(
                        file.config_rows(table).unwrap().is_empty(),
                        "{field} {table}"
                    );
                }
            }
        }
    }
}

#[test]
fn explicit_catalog_edit_survives_reload() {
    let dir = scratch("catalog-property");
    let source = ordinary_first_source(&dir, true);
    let db = dir.join("db");
    let run_file = |args: &[&str], path: &Path| {
        let mut command = vec!["--telemetry".into(), "infobase".into()];
        command.extend(args.iter().map(std::ffi::OsString::from));
        command.extend([db_path(&db), "--platform=8.5.1.1529".into()]);
        if args == ["create"] {
            command.extend([
                "--locale=ru_RU".into(),
                "--apply".into(),
                format!("--import={}", path.display()).into(),
            ]);
        } else {
            command.push(path.into());
        }
        run_without_platform(&command)
    };
    ok(&run_file(&["create"], &source));
    let tree = dir.join("before");
    ok(&run_file(&["config", "export"], &tree));
    let path = tree.join("Catalogs/CovTemplate.xml");
    let original = fs::read_to_string(&path).unwrap();
    let data = db.join("1Cv8.1CD");
    let before = fs::read(&data).unwrap();
    let select = || {
        run_without_platform(&[
            "--telemetry".into(),
            "infobase".into(),
            "config".into(),
            "import".into(),
            "files".into(),
            db_path(&db),
            "--platform=8.5.1.1529".into(),
            format!("--base-dir={}", tree.display()).into(),
            "--partial".into(),
            "Catalogs/CovTemplate.xml".into(),
        ])
    };
    for (field, old, new) in [
        ("CodeLength", "9", "11"),
        ("LevelCount", "2", "3"),
        ("CheckUnique", "true", "false"),
        ("Autonumbering", "true", "false"),
    ] {
        let tag = format!("<{field}>{old}</{field}>");
        assert!(original.contains(&tag));
        for replacement in [None, Some(""), Some(new)] {
            let tag_value = replacement
                .map(|v| format!("<{field}>{v}</{field}>"))
                .unwrap_or_default();
            fs::write(&path, original.replace(&tag, &tag_value)).unwrap();
            let selected = select();
            assert!(!selected.status.success());
            assert!(
                String::from_utf8_lossy(&selected.stderr).contains("Catalog"),
                "{}",
                String::from_utf8_lossy(&selected.stderr)
            );
            assert!(fs::read(&data).unwrap() == before);
            if replacement != Some(new) {
                let refused = run_file(&["config", "import"], &tree);
                assert!(!refused.status.success());
                assert!(fs::read(&data).unwrap() == before);
            }
        }
    }
    let invalid = original.replace(
        "<LevelCount>2</LevelCount>",
        "<LevelCount>4294967296</LevelCount>",
    );
    assert_ne!(original, invalid);
    fs::write(&path, invalid).unwrap();
    let rejected = run_file(&["config", "import"], &tree);
    assert!(
        !rejected.status.success(),
        "accepted overflowing LevelCount"
    );
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("LevelCount"));
    fs::write(&path, &original).unwrap();
    let unchanged = dir.join("unchanged");
    ok(&run_file(&["config", "export"], &unchanged));
    assert_same_tree(&tree, &unchanged, &["ConfigDumpInfo.xml"]);
    let edited = original.replace(
        "<CheckUnique>true</CheckUnique>",
        "<CheckUnique>false</CheckUnique>",
    );
    assert_ne!(original, edited);
    fs::write(path, edited).unwrap();
    ok(&run_file(&["config", "import"], &tree));
    let back = dir.join("after");
    ok(&run_file(&["config", "export"], &back));
    assert_same_tree(&tree, &back, &["ConfigDumpInfo.xml"]);
}

#[test]
fn selected_module_flag_requires_explicit_value_and_preserves_body() {
    const OWNER: &str = "CommonModules/ФайловаяБазаПроверка.xml";
    const BODY: &str = "CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl";
    const FLAG: &str = "<ClientOrdinaryApplication>true</ClientOrdinaryApplication>";
    let dir = scratch("selected-ordinary-flag");
    let source = ordinary_first_source(&dir, true);
    let descriptor = source.join(OWNER);
    let xml = fs::read_to_string(&descriptor).unwrap();
    assert!(xml.contains(FLAG));
    let body = fs::read(source.join(BODY)).unwrap();
    assert!(!body.is_empty());
    let platform = "--platform=8.5.1.1529";
    for old in [true, false] {
        let db = dir.join(format!("base-{old}"));
        let owner = |flag: bool| {
            xml.replace(
                FLAG,
                &format!("<ClientOrdinaryApplication>{flag}</ClientOrdinaryApplication>"),
            )
        };
        fs::write(&descriptor, owner(old)).unwrap();
        ok(&run_without_platform(&[
            "--telemetry".into(),
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.into(),
            "--locale=ru_RU".into(),
            "--apply".into(),
            format!("--import={}", source.display()).into(),
        ]));
        let select = || {
            run_without_platform(&[
                "--telemetry".into(),
                "infobase".into(),
                "config".into(),
                "import".into(),
                "files".into(),
                db_path(&db),
                platform.into(),
                format!("--base-dir={}", source.display()).into(),
                "--partial".into(),
                OWNER.into(),
            ])
        };
        let data = db.join("1Cv8.1CD");
        let before = fs::read(&data).unwrap();
        fs::write(&descriptor, xml.replace(FLAG, "")).unwrap();
        let refused = select();
        assert!(!refused.status.success());
        assert!(String::from_utf8_lossy(&refused.stderr).contains("ClientOrdinaryApplication"));
        assert!(fs::read(data).unwrap() == before);

        fs::write(&descriptor, owner(!old)).unwrap();
        ok(&select());
        let after = dir.join(format!("after-{old}"));
        ok(&run_without_platform(&[
            "--telemetry".into(),
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(&db),
            platform.into(),
            after.clone().into_os_string(),
        ]));
        assert_eq!(fs::read_to_string(after.join(OWNER)).unwrap(), owner(!old));
        assert_eq!(fs::read(after.join(BODY)).unwrap(), body);
    }
}

#[test]
fn editor_scalar_template_advances_owner_and_body_on_1150() {
    use ibcmd_rs::{
        file_import::{self, Selection},
        platform,
    };
    use selected_scalar_templates::{CHANGED, INITIAL, TEMPLATES};
    use std::sync::Arc;

    let dir = scratch("editor-template-owner");
    let source = ordinary_first_source(&dir, true);
    let root = source.join("Configuration.xml");
    let mut configuration = fs::read(&root).unwrap();
    let mut descriptors = vec![(root, Arc::new(configuration.clone()))];
    selected_scalar_templates::append(
        &fixtures(),
        &source,
        true,
        &mut configuration,
        &mut descriptors,
    );
    for (path, bytes) in descriptors {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes.as_slice()).unwrap();
    }
    for (i, (name, _, ext, _)) in TEMPLATES.iter().enumerate() {
        let path = source.join(format!("CommonTemplates/{name}/Ext/Template.{ext}"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, INITIAL[i]).unwrap();
    }
    let db = dir.join("db");
    let profile = "--platform=8.5.1.1150";
    ok(&run_without_platform(&[
        "--telemetry".into(),
        "infobase".into(),
        "create".into(),
        db_path(&db),
        profile.into(),
        "--locale=en_US".into(),
        format!("--import={}", source.display()).into(),
        "--apply".into(),
    ]));
    let baseline = dir.join("before");
    ok(&run_without_platform(&[
        "--telemetry".into(),
        "infobase".into(),
        "config".into(),
        "export".into(),
        db_path(&db),
        profile.into(),
        baseline.clone().into_os_string(),
    ]));
    let i = TEMPLATES.iter().position(|t| t.2 == "txt").unwrap();
    let body = format!("CommonTemplates/{}/Ext/Template.txt", TEMPLATES[i].0);
    fs::write(source.join(&body), CHANGED[i]).unwrap();
    let prepare = || {
        file_import::prepare(
            &db,
            &source,
            &Selection {
                files: vec![body.clone()],
                ..Default::default()
            },
            platform::parse_flag("8.5.1.1150").unwrap(),
        )
        .unwrap()
    };
    let file = db.join("1Cv8.1CD");
    let original = fs::read(&file).unwrap();
    // Reject a stale preview, then prepare the new bytes in the same server.
    let preview = prepare();
    assert!(preview.summary().ready);
    let replacement = b"\xef\xbb\xbfsecond edit\r\n";
    fs::write(source.join(&body), replacement).unwrap();
    assert!(preview.publish(&db).is_err());
    let plan = prepare();
    assert!(plan.summary().ready);
    assert_eq!(fs::read(&file).unwrap(), original);
    plan.publish(&db).unwrap();
    ok(&run_without_platform(&[
        "--telemetry".into(),
        "infobase".into(),
        "config".into(),
        "apply".into(),
        db_path(&db),
        profile.into(),
        "--dynamic=disable".into(),
    ]));
    let out = dir.join("after");
    ok(&run_without_platform(&[
        "--telemetry".into(),
        "infobase".into(),
        "config".into(),
        "export".into(),
        db_path(&db),
        profile.into(),
        out.clone().into_os_string(),
    ]));
    assert_eq!(fs::read(out.join(&body)).unwrap(), replacement);
    fs::write(baseline.join(&body), replacement).unwrap();
    assert_same_tree(&baseline, &out, &["ConfigDumpInfo.xml"]);
}

#[path = "common/catalog_source.rs"]
mod catalog_source;

#[test]
fn editor_selected_catalog_preserves_unselected_files() {
    // The offline compiler permits one compilation per process. Children
    // receive only a case number and create their own isolated File bases.
    const CASE: &str = "IBCMD_CATALOG_SELECTION_CASE";
    let mut cases = Vec::new();
    for build in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        for (field, a, b) in [
            ("CheckUnique", "true", "false"),
            ("Autonumbering", "true", "false"),
            ("CodeLength", "9", "11"),
            ("LevelCount", "2", "3"),
        ] {
            for (old, new) in [(a, b), (b, a)] {
                for input in [Some(new), None, Some("")] {
                    cases.push((build, "CovTemplate", field, a, old, input));
                }
            }
        }
        cases.push((
            build,
            "CovCodeLength_0__InputByStringDescription",
            "CodeLength",
            "0",
            "9",
            Some("0"),
        ));
    }
    if let Ok(index) = std::env::var(CASE) {
        let (build, name, field, initial, old, input) = cases[index.parse::<usize>().unwrap()];
        editor_catalog_change(build, name, field, initial, old, input);
        println!("verified Catalog case {index}");
        return;
    }
    for (index, case) in cases.iter().enumerate() {
        let run = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "file_infobase::editor_selected_catalog_preserves_unselected_files",
                "--nocapture",
            ])
            .env(CASE, index.to_string())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && stdout.contains(&format!("verified Catalog case {index}")),
            "{case:?}: {stdout} {}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

fn editor_catalog_change(
    build: &str,
    name: &str,
    field: &str,
    initial: &str,
    old: &str,
    input: Option<&str>,
) {
    use ibcmd_rs::{
        file_import::{self, Selection},
        platform,
    };

    let dir = scratch("editor-catalog");
    let source = dir.join("source");
    let db = dir.join("db");
    let owner = format!("Catalogs/{name}.xml");
    let path = source.join(&owner);
    let original = catalog_source::write(&source, build, name);
    let tag = format!("<{field}>{initial}</{field}>");
    assert_eq!(original.matches(&tag).count(), 1);
    let scalar = |value: &str| original.replace(&tag, &format!("<{field}>{value}</{field}>"));
    fs::write(&path, scalar(old)).unwrap();
    let profile = format!("--platform={build}");
    ok(&run_without_platform(&[
        "--telemetry".into(),
        "infobase".into(),
        "create".into(),
        db_path(&db),
        profile.clone().into(),
        "--locale=ru_RU".into(),
        "--apply".into(),
        format!("--import={}", source.display()).into(),
    ]));
    let export = |target: &Path| {
        ok(&run_without_platform(&[
            "--telemetry".into(),
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(&db),
            profile.clone().into(),
            target.into(),
        ]));
        assert_same_tree(&source, target, &["ConfigDumpInfo.xml"]);
    };
    export(&dir.join("before"));
    let data = db.join("1Cv8.1CD");
    let before = fs::read(&data).unwrap();
    let backup = ibcmd_filedb::backup_file(&db);
    let read_backup = || match fs::read(&backup) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => panic!("read backup: {e}"),
    };
    let previous_backup = read_backup();
    let language = source.join("Languages/English.xml");
    let expected = fs::read_to_string(&language).unwrap();
    let stale = expected.replace("<Comment/>", "<Comment>not selected</Comment>");
    assert_ne!(expected, stale);
    fs::write(&language, stale).unwrap();
    let selection = Selection {
        files: vec![owner.clone()],
        ..Selection::default()
    };
    let prepare = || {
        file_import::prepare(
            &db,
            &source,
            &selection,
            platform::parse_flag(build).unwrap(),
        )
    };
    fs::write(
        &path,
        input
            .map(scalar)
            .unwrap_or_else(|| original.replace(&tag, "")),
    )
    .unwrap();
    if input.is_none_or(str::is_empty) {
        let err = prepare().err().unwrap_or_else(|| {
            panic!("{build} {field} from {old}: accepted incomplete descriptor")
        });
        let message = format!("{err:#}");
        assert!(
            message.contains(field) || message.contains(&owner),
            "{build} {field} from {old}: {message}"
        );
        assert!(fs::read(&data).unwrap() == before);
        assert!(read_backup() == previous_backup);
        return;
    }
    let plan = prepare().unwrap_or_else(|e| panic!("{build} {field} {old} -> {input:?}: {e:#}"));
    assert!(plan.summary().ready);
    assert_eq!(plan.summary().files, vec![owner]);
    assert!(fs::read(&data).unwrap() == before);
    assert!(read_backup() == previous_backup);
    plan.publish(&db).unwrap();
    assert!(fs::read(&backup).unwrap() == before);
    fs::write(language, expected).unwrap();
    export(&dir.join("after"));
}
