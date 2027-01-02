//! Native 8.3.27 clean-room file infobases: two independent extensions, one
//! adopting a common module. Expected hashes come from ibcmd, not our writer.
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/extensions-8327")
}
fn setup(tag: &str, state: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("file-extension-{tag}-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixture().join(format!("{state}.1CD.gz"))).unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(root.join("1Cv8.1CD"), bytes).unwrap();
    Scratch(root)
}
fn export(root: &Path, name: &str, output: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "export", "--platform=8.3.27"])
        .arg(format!("--db-path={}", root.display()))
        .arg(format!("--extension={name}"))
        .arg(output)
        .output()
        .unwrap()
}
fn hashes(root: &Path) -> BTreeMap<String, String> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
                format!("{:x}", Sha256::digest(fs::read(e.path()).unwrap())),
            )
        })
        .collect()
}

fn export_all(root: &Path, output: &Path, platform: &str) -> Output {
    export_all_report(root, output, platform, None)
}

fn export_all_report(root: &Path, output: &Path, platform: &str, report: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .env("PATH", "")
        .args(["infobase", "config", "export", "all-extensions"])
        .arg(format!("--platform={platform}"))
        .arg(format!("--db-path={}", root.display()));
    if let Some(report) = report {
        command.arg(format!("--report={}", report.display()));
    }
    command.arg(output).output().unwrap()
}

#[test]
fn all_file_extensions_match_independent_native_active_trees() {
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture().join("native-hashes.json")).unwrap()).unwrap();
    let root = setup("bundle-active", "applied");
    let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let output = root.0.join("bundle");
    let report_path = root.0.join("receipt.json");
    let result = export_all_report(&root.0, &output, "8.3.27.2214", Some(&report_path));
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let names = fs::read_dir(&output)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        names,
        ["ДругоеРасширение".to_owned(), "ТестРасширение".to_owned()]
            .into_iter()
            .collect()
    );
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    let reported_names = report["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap().to_owned())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(reported_names, names);
    for name in names {
        assert_eq!(
            serde_json::to_value(hashes(&output.join(&name))).unwrap(),
            expected["cases"]["applied"][name.as_str()],
            "bundle/{name}"
        );
    }
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
    let original = hashes(&output);
    assert!(!export_all(&root.0, &output, "8.3.27.2214").status.success());
    assert_eq!(hashes(&output), original);
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn all_file_extensions_refuse_prepared_and_export_an_empty_inventory() {
    for state in ["staged", "mixed"] {
        let root = setup("bundle-prepared", state);
        let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
        let output = root.0.join("bundle");
        assert!(!export_all(&root.0, &output, "8.3.27.2214").status.success());
        assert!(!output.exists());
        assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
    }
    let lab = Scratch(std::env::temp_dir().join(format!(
        "file-extension-bundle-empty-{}",
        uuid::Uuid::new_v4()
    )));
    fs::create_dir(&lab.0).unwrap();
    let path = lab.0.join("1Cv8.1CD");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixture().parent().unwrap().join("ru-empty.1CD.gz")).unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(&path, &bytes).unwrap();
    let output = lab.0.join("bundle");
    let result = export_all(&lab.0, &output, "8.3.27.2214");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.is_dir() && fs::read_dir(&output).unwrap().next().is_none());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn modern_file_named_and_bundle_publish_the_observed_80501_cas_tree() {
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_dump::mssql_dump::cas::{CasHash, CasManifest};
    use ibcmd_filedb::{Cell, ConfigRow, Mutation, Timestamp};
    use ibcmd_mssql_extensions::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
    };
    use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;

    // Reuse only the existing measured public registry envelope, replace its
    // CAS reference, and put that synthetic record on a genuinely own-created
    // modern physical File. No extension activation or security change is
    // being performed or claimed by this fixture.
    let seed = setup("modern-envelope", "applied");
    let mut retained = ibcmd_filedb::FileDb::open(&seed.0).unwrap();
    let template = retained.extension_registry_inventory().unwrap().remove(0);
    drop(retained);
    let lab = Scratch(std::env::temp_dir().join(format!(
        "file-extension-modern-cas-{}",
        uuid::Uuid::new_v4()
    )));
    fs::create_dir(&lab.0).unwrap();
    let db = lab.0.join("db");
    let created = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("PATH", "")
        .args([
            "infobase",
            "create",
            "--platform=8.5.1.1529",
            "--create-database",
            "--locale=ru_RU",
        ])
        .arg(format!("--db-path={}", db.display()))
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/external");
    let archive = ibcmd_cf::archive::decode_packed_archive(
        fs::File::open(fixture_root.join("test_extension/input.cfe")).unwrap(),
        ResourceLimits::default(),
        StorageProfileId::parse("storage:fixture-cfe").unwrap(),
    )
    .unwrap();
    let (_, _, entries) = archive.into_parts();
    let mut logical = entries
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect::<BTreeMap<_, _>>();
    let manifest = CasManifest::decode_source(&logical.remove("configinfo").unwrap()).unwrap();
    let identity = ConfigInfoIdentity {
        storage_format: 80501,
        configuration_id: manifest.identity().configuration_id,
        descriptor: manifest.identity().descriptor.clone(),
        features: manifest.identity().features.clone(),
    };
    let stage = logical
        .iter()
        .map(|(name, bytes)| ExtensionStageRow::new(name, bytes.clone()))
        .collect::<Vec<_>>();
    let packed = ibcmd_module_blob::deflate_raw(
        &generate_container_configinfo_manifest(&identity, &stage).unwrap(),
    )
    .unwrap();
    let root = CasHash::for_packed_bytes(&packed);
    let mut blobs = BTreeMap::from([(root, packed.clone())]);
    for bytes in logical.into_values() {
        blobs.insert(CasHash::for_packed_bytes(&bytes), bytes);
    }
    let stamp = Timestamp::new(2026, 1, 1, 0, 0, 0).unwrap();
    let mut cas = Vec::new();
    for (hash, bytes) in blobs {
        let split = bytes.len() / 2;
        for (part, payload) in [&bytes[..split], &bytes[split..]].into_iter().enumerate() {
            cas.push(ConfigRow {
                file_name: hash.to_hex(),
                part_no: part as u32,
                creation: stamp,
                modified: stamp,
                attributes: 0,
                data_size: bytes.len() as u64,
                binary: payload.to_vec(),
            });
        }
    }
    let mut info = template.zipped_info.clone();
    info[L::MAGIC.len()..L::PREFIX_BYTES].copy_from_slice(root.as_bytes());
    let reader = ibcmd_filedb::FileDb::open(&db).unwrap();
    let row = reader
        .table("_EXTENSIONSINFO")
        .unwrap()
        .fields
        .iter()
        .map(|field| match field.name.as_str() {
            "_IDRREF" => Cell::Binary(template.physical_id.to_vec()),
            "_EXTENSIONORDER" => Cell::Number(template.order.to_string()),
            "_EXTNAME" => Cell::String("Современное".into()),
            "_UPDATETIME" => Cell::DateTime(stamp),
            "_EXTENSIONUSEPURPOSE" => Cell::Number(template.purpose.to_string()),
            "_EXTENSIONSCOPE" => Cell::Number(template.scope.to_string()),
            "_EXTENSIONZIPPEDINFO" => Cell::Binary(info.clone()),
            "_MASTERNODE" => Cell::String(L::EMPTY_FILE_MASTER_NODE.into()),
            "_USEDINDISTRIBUTEDINFOBASE" => Cell::Bool(template.used_in_distributed_infobase),
            "_VERSION" => Cell::RowVersion([1; 16]),
            unknown => panic!("unclassified synthetic registry field {unknown}"),
        })
        .collect::<Vec<_>>();
    drop(reader);
    ibcmd_filedb::open_for_write(&db)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "CONFIGCAS",
                rows: &cas,
            },
            Mutation::Rows {
                table: "_EXTENSIONSINFO",
                rows: &[row],
            },
        ])
        .unwrap();
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
    let expected = hashes(&fixture_root.join("v85_extension/test_extension"));
    let named = |destination: &Path, platform: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command
            .env("PATH", "")
            .args(["infobase", "config", "export", "--extension=Современное"])
            .arg(format!("--db-path={}", db.display()));
        if let Some(platform) = platform {
            command.arg(format!("--platform={platform}"));
        }
        command.arg(destination).output().unwrap()
    };
    for (tag, platform) in [("explicit", Some("8.5.1.1529")), ("inferred", None)] {
        let out = lab.0.join(tag);
        let run = named(&out, platform);
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(hashes(&out), expected);
    }
    let bundle = lab.0.join("bundle");
    let run = export_all(&db, &bundle, "8.5.1.1529");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(hashes(&bundle.join("Современное")), expected);
    assert_eq!(fs::read_dir(&bundle).unwrap().count(), 1);

    // The ordinary database binding applies to bundles as to named exports,
    // but must not trigger a separate compatibility read of the (empty) main
    // configuration. A mismatched configured profile fails before publishing.
    let configured_bundle = |destination: &Path, explicit: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command
            .env("PATH", "")
            .env_remove("IBCMD_RS_PLATFORM")
            .current_dir(&lab.0)
            .args(["infobase", "config", "export", "all-extensions"])
            .arg(format!("--db-path={}", db.display()));
        if let Some(platform) = explicit {
            command.arg(format!("--platform={platform}"));
        }
        command.arg(destination).output().unwrap()
    };
    let settings_path = lab.0.join("ibcmd-rs.toml");
    fs::write(
        &settings_path,
        "[[database]]\nname = \"*db\"\nplatform = \"8.3.27.2214\"\n",
    )
    .unwrap();
    let wrong_bundle = lab.0.join("wrong-configured-bundle");
    assert!(!configured_bundle(&wrong_bundle, None).status.success());
    assert!(!wrong_bundle.exists());
    let explicit_bundle = lab.0.join("explicit-over-configured-bundle");
    let run = configured_bundle(&explicit_bundle, Some("8.5.1.1529"));
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(hashes(&explicit_bundle.join("Современное")), expected);
    fs::write(
        &settings_path,
        "[[database]]\nname = \"*db\"\nplatform = \"8.5.1.1529\"\n",
    )
    .unwrap();
    let selected_bundle = lab.0.join("configured-bundle");
    let run = configured_bundle(&selected_bundle, None);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(hashes(&selected_bundle.join("Современное")), expected);

    let wrong = lab.0.join("wrong");
    assert!(!named(&wrong, Some("8.3.27.2214")).status.success());
    assert!(!wrong.exists());
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);

    // First import has a registry namespace and no active CAS digest. Its
    // complete stage can be exported by name, never as an active bundle.
    let prefix = ibcmd_mssql_extensions::mssql_extension_stage::extension_namespace_prefix(
        template.physical_id,
    );
    let mut prepared = stage
        .into_iter()
        .chain([ExtensionStageRow::new("configinfo", packed)])
        .map(|entry| ConfigRow {
            file_name: format!("{prefix}__{}", entry.logical_name),
            part_no: 0,
            creation: stamp,
            modified: stamp,
            attributes: 0,
            data_size: entry.data_size(),
            binary: entry.binary_data,
        })
        .collect::<Vec<_>>();
    let mut registry = ibcmd_filedb::FileDb::open(&db).unwrap();
    let mut pending = registry.rows("_EXTENSIONSINFO").unwrap();
    for (field, cell) in registry
        .table("_EXTENSIONSINFO")
        .unwrap()
        .fields
        .iter()
        .zip(&mut pending[0])
    {
        match (field.name.as_str(), cell) {
            ("_EXTENSIONZIPPEDINFO", Cell::Binary(bytes)) => {
                bytes[L::MAGIC.len()..L::PREFIX_BYTES].fill(0)
            }
            ("_EXTENSIONUSEPURPOSE", Cell::Number(n)) => *n = "1".into(),
            ("_UPDATETIME", Cell::DateTime(time)) => *time = Timestamp([0; 7]),
            _ => {}
        }
    }
    drop(registry);
    ibcmd_filedb::open_for_write(&db)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "CONFIGCAS",
                rows: &[],
            },
            Mutation::Config {
                table: "CONFIGCASSAVE",
                rows: &prepared,
            },
            Mutation::Rows {
                table: "_EXTENSIONSINFO",
                rows: &pending,
            },
        ])
        .unwrap();
    let out = lab.0.join("prepared");
    let run = named(&out, None);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(hashes(&out), expected);
    assert!(
        !export_all(&db, &lab.0.join("prepared-bundle"), "8.5.1.1529")
            .status
            .success()
    );
    prepared.remove(0);
    ibcmd_filedb::replace_config_table(&db, "CONFIGCASSAVE", &prepared).unwrap();
    let out = lab.0.join("incomplete");
    assert!(!named(&out, None).status.success());
    assert!(!out.exists());
}

/// Two independently named compact active CAS images in an actual own
/// created 1CD. The extension setup is a test-only physical fixture, not
/// an extension-install command.
fn property_fixture(platform: &str, format: u32) -> Scratch {
    use ibcmd_dump::mssql_dump::cas::CasHash;
    use ibcmd_filedb::{
        Cell, ConfigRow, Field, FieldKind, IndexDefinition, IndexField, Mutation, TableDefinition,
        Timestamp,
    };
    use ibcmd_mssql_extensions::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
    };
    use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
    let root = Scratch(
        std::env::temp_dir().join(format!("file-extension-property-{}", uuid::Uuid::new_v4())),
    );
    fs::create_dir(&root.0).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/file-infobase")
        .join(if format == 80327 {
            "empty-xml-8.3.27"
        } else {
            "tiny-source"
        });
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("PATH", "")
        .args([
            "infobase",
            "create",
            "--create-database",
            "--locale=en_US",
            "--apply",
        ])
        .arg(format!("--db-path={}", root.0.display()))
        .arg(format!("--platform={platform}"))
        .arg(format!("--import={}", source.display()))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut cas = Vec::new();
    let mut registry = Vec::new();
    for (i, name) in ["E", "Other"].into_iter().enumerate() {
        let owner = uuid::Uuid::from_u128(0x902100 + i as u128);
        let payload =
            ibcmd_module_blob::deflate_raw(format!("clean-room extension body {i}").as_bytes())
                .unwrap();
        let content = CasHash::for_packed_bytes(&payload);
        let identity = ConfigInfoIdentity {
            storage_format: format,
            configuration_id: owner,
            descriptor: vec![],
            features: Vec::new(),
        };
        let manifest = ibcmd_module_blob::deflate_raw(
            &generate_container_configinfo_manifest(
                &identity,
                &[ExtensionStageRow::new(owner.to_string(), payload.clone())],
            )
            .unwrap(),
        )
        .unwrap();
        let root_hash = CasHash::for_packed_bytes(&manifest);
        for (hash, binary) in [(content, payload), (root_hash, manifest)] {
            cas.push(ConfigRow {
                file_name: hash.to_hex(),
                part_no: 0,
                creation: Timestamp([0; 7]),
                modified: Timestamp([0; 7]),
                attributes: 0,
                data_size: binary.len() as u64,
                binary,
            });
        }
        let mut blob = property_witnesses()[0].clone();
        blob[L::MAGIC.len()..L::PREFIX_BYTES].copy_from_slice(root_hash.as_bytes());
        blob[L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.start
            ..L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.end]
            .fill(0);
        let mut version = [0; 16];
        version[..4].copy_from_slice(&1u32.to_le_bytes());
        version[8..12].copy_from_slice(&1u32.to_le_bytes());
        registry.push(vec![
            Cell::Binary(
                uuid::Uuid::from_u128(0x902200 + i as u128)
                    .as_bytes()
                    .to_vec(),
            ),
            Cell::Number((i + 1).to_string()),
            Cell::String(name.into()),
            Cell::DateTime(Timestamp([0; 7])),
            Cell::Number("2".into()),
            Cell::Number("1".into()),
            Cell::Binary(blob),
            Cell::String(L::EMPTY_FILE_MASTER_NODE.into()),
            Cell::Bool(false),
            Cell::RowVersion(version),
        ]);
    }
    let control = TableDefinition {
        name: "EXTCONTROL".into(),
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
    ibcmd_filedb::open_for_write(&root.0)
        .unwrap()
        .mutate(&[
            Mutation::Config {
                table: "CONFIGCAS",
                rows: &cas,
            },
            Mutation::Rows {
                table: "_EXTENSIONSINFO",
                rows: &registry,
            },
            Mutation::Define {
                definition: &control,
                rows: &[vec![Cell::Binary(vec![0x42; 16])]],
            },
        ])
        .unwrap();
    root
}

fn property_witnesses() -> [Vec<u8>; 7] {
    // The two native profiles agreed after normalizing only CAS digest and
    // metadata UUID. These rows are measured, not generated by the planner.
    [
      "43c29a141111111111111111111111111111111111111111a19a08000000030000000081819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81818220",
      "43c29a141111111111111111111111111111111111111111a29a080000000a0000000081819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81818220",
      "43c29a141111111111111111111111111111111111111111a29a080000000b0000000082819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81818220",
      "43c29a141111111111111111111111111111111111111111a29a080000000c0000000082819a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
      "43c29a141111111111111111111111111111111111111111a29a080000000d0000000082970b22043504410442041f0440043e04440438043b044c049a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
      "43c29a141111111111111111111111111111111111111111a29a080000000e00000000829a1350726f6265202251756f746564225c506174689a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
      "43c29a141111111111111111111111111111111111111111a29a080000000f00000000829a1350726f6265202251756f746564225c506174689a307b2223222c30303030303030302d303030302d343030302d383030302d3030303030303030303061612c0a7b307d0a7d81828220",
    ].map(|hex|hex.as_bytes().chunks_exact(2).map(|pair|u8::from_str_radix(std::str::from_utf8(pair).unwrap(),16).unwrap()).collect())
}

#[test]
fn own_extension_property_update_exact_epochs_and_rows_on_both_file_profiles() {
    use ibcmd_filedb::{Cell, FileDb, Mutation, Row};
    use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
    for (platform, format) in [("8.3.27.2214", 80327), ("8.5.1.1529", 80501)] {
        let lab = property_fixture(platform, format);
        let file = lab.0.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(&lab.0);
        let capture = || {
            let mut db = FileDb::open(&lab.0).unwrap();
            let names = db.tables().map(|t| t.name.clone()).collect::<Vec<_>>();
            names
                .into_iter()
                .map(|n| {
                    let rows = db.rows(&n).unwrap();
                    (n, rows)
                })
                .collect::<BTreeMap<String, Vec<Row>>>()
        };
        let query = |name: &str, args: &[&str], profile: &str| {
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .env("PATH", "")
                .args(["infobase", "config", "extension", "update"])
                .arg(format!("--name={name}"))
                .arg(format!("--db-path={}", lab.0.display()))
                .arg(format!("--platform={profile}"))
                .args(args)
                .output()
                .unwrap()
        };
        let snapshot = || {
            ibcmd_filedb::open_for_write(&lab.0)
                .unwrap()
                .extension_registry_write_snapshot()
                .unwrap()
        };
        let base = capture();
        let initial = snapshot();
        let original_digest =
            initial.entries[0].entry.zipped_info[L::MAGIC.len()..L::PREFIX_BYTES].to_vec();
        let args = [
            "--unsafe-action-protection=yes",
            "--safe-mode=yes",
            "--active=yes",
            "--security-profile-name=ТестПрофиль",
            "--security-profile-name=Probe \"Quoted\"\\Path",
            "--used-in-distributed-infobase=yes",
        ];
        for (i, arg) in args.into_iter().enumerate() {
            let before = fs::read(&file).unwrap();
            let previous = snapshot();
            let old = previous
                .entries
                .iter()
                .find(|e| e.entry.name == "E")
                .unwrap();
            let old_counter = u32::from_le_bytes(old.row_version[8..12].try_into().unwrap());
            let result = query("E", &[arg], platform);
            assert!(
                result.status.success(),
                "{platform}/{arg}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            let after = snapshot();
            let selected = after.entries.iter().find(|e| e.entry.name == "E").unwrap();
            assert_eq!(after.record_counter, previous.record_counter + 1);
            assert_eq!(&selected.row_version[..8], &old.row_version[..8]);
            assert_eq!(
                &selected.row_version[8..12],
                &after.record_counter.to_le_bytes()
            );
            assert_eq!(&selected.row_version[12..], [0; 4]);
            let mut expected = property_witnesses()[i + 1].clone();
            expected[L::MAGIC.len()..L::PREFIX_BYTES].copy_from_slice(&original_digest);
            expected[L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.start
                ..L::PREFIX_BYTES + L::PRIOR_ROW_VERSION.end]
                .copy_from_slice(&(u64::from(old_counter) << 32).to_be_bytes());
            assert_eq!(selected.entry.zipped_info, expected, "{platform}/{arg}");
            assert_eq!(selected.entry.used_in_distributed_infobase, i == 5);
            assert_eq!(fs::read(&backup).unwrap(), before);
            let actual = capture();
            assert_eq!(
                actual.keys().collect::<Vec<_>>(),
                base.keys().collect::<Vec<_>>()
            );
            for (name, rows) in &base {
                if name != "_EXTENSIONSINFO" {
                    assert_eq!(&actual[name], rows, "{platform}/{name}");
                }
            }
            assert_eq!(actual["_EXTENSIONSINFO"][1], base["_EXTENSIONSINFO"][1]);
            assert_eq!(
                actual["_EXTENSIONSINFO"][0][3],
                Cell::DateTime(ibcmd_filedb::Timestamp([0; 7]))
            );
            let written = fs::read(&file).unwrap();
            let again = query("E", &[arg], platform);
            assert!(
                again.status.success(),
                "{}",
                String::from_utf8_lossy(&again.stderr)
            );
            assert_eq!(fs::read(&file).unwrap(), written);
            assert_eq!(fs::read(&backup).unwrap(), before);
        }
        let settled = fs::read(&file).unwrap();
        let saved = fs::read(&backup).unwrap();
        let scope = query("E", &["--scope=infobase"], platform);
        assert!(
            scope.status.success(),
            "{}",
            String::from_utf8_lossy(&scope.stderr)
        );
        assert_eq!(fs::read(&file).unwrap(), settled);
        assert_eq!(fs::read(&backup).unwrap(), saved);
        for (name, args, profile) in [
            ("e", vec!["--active=no"], platform),
            ("E", vec!["--scope=data-separation"], platform),
            ("E", vec!["--active=yes", "--active=no"], platform),
            ("E", vec!["--security-profile-name=bad\nprofile"], platform),
            (
                "E",
                vec!["--active=no"],
                if format == 80327 {
                    "8.5.1.1529"
                } else {
                    "8.3.27.2214"
                },
            ),
        ] {
            assert!(
                !query(name, &args, profile).status.success(),
                "{name}/{args:?}"
            );
            assert_eq!(fs::read(&file).unwrap(), settled);
            assert_eq!(fs::read(&backup).unwrap(), saved);
        }
        // A pending stage must not be mistaken for a settled registry.
        // The private candidate's physical record epoch is also an admission
        // receipt. A wrong expected epoch cannot publish the candidate.
        let mut session = ibcmd_filedb::open_for_write(&lab.0).unwrap();
        let source = session.snapshot().unwrap();
        let preimage = session.extension_registry_write_snapshot().unwrap();
        let selected = preimage.entries[0].clone();
        let wrong_epoch = preimage.record_counter + 2;
        let candidate = preimage
            .replace_selected(
                selected.entry.physical_id,
                selected.entry.zipped_info,
                selected.entry.used_in_distributed_infobase,
                selected.row_version,
            )
            .unwrap();
        assert!(
            session
                .mutate_registry_at_snapshot_guarded(&source, &candidate, wrong_epoch, |_| Ok(()))
                .is_err()
        );
        assert_eq!(fs::read(&file).unwrap(), settled);
        assert_eq!(fs::read(&backup).unwrap(), saved);
        let mut session = ibcmd_filedb::open_for_write(&lab.0).unwrap();
        let config = session.config_rows("CONFIG").unwrap();
        assert!(!config.is_empty());
        session
            .mutate(&[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &config,
            }])
            .unwrap();
        let pending = fs::read(&file).unwrap();
        let saved = fs::read(&backup).unwrap();
        assert!(!query("E", &["--active=no"], platform).status.success());
        assert_eq!(fs::read(&file).unwrap(), pending);
        assert_eq!(fs::read(&backup).unwrap(), saved);
    }
}

#[test]
fn own_extension_update_changes_the_tracked_native_file_registry_and_nothing_else() {
    use ibcmd_filedb::{Cell, FileDb, Row};
    let lab = setup("property-native", "applied");
    let file = lab.0.join("1Cv8.1CD");
    let initial = fs::read(&file).unwrap();
    let capture = || {
        let mut db = FileDb::open(&lab.0).unwrap();
        let names = db.tables().map(|t| t.name.clone()).collect::<Vec<_>>();
        names
            .into_iter()
            .map(|name| {
                let rows = db.rows(&name).unwrap();
                (name, rows)
            })
            .collect::<BTreeMap<String, Vec<Row>>>()
    };
    let before = capture();
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("PATH", "")
        .args([
            "infobase",
            "config",
            "extension",
            "update",
            "--name=ТестРасширение",
            "--active=no",
            "--safe-mode=no",
            "--unsafe-action-protection=no",
            "--security-profile-name=ТестПрофиль",
            "--used-in-distributed-infobase=yes",
        ])
        .arg(format!("--db-path={}", lab.0.display()))
        .arg("--platform=8.3.27.2214")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let after = capture();
    for (name, rows) in before.iter() {
        if name != "_EXTENSIONSINFO" {
            assert_eq!(rows, &after[name], "{name}");
        }
    }
    for (old, new) in before["_EXTENSIONSINFO"]
        .iter()
        .zip(&after["_EXTENSIONSINFO"])
    {
        if old[2] != Cell::String("ТестРасширение".into()) {
            assert_eq!(old, new);
        } else {
            for n in [0, 1, 2, 4, 5, 7] {
                assert_eq!(old[n], new[n]);
            }
            assert_eq!(new[3], Cell::DateTime(ibcmd_filedb::Timestamp([0; 7])));
            assert_eq!(new[8], Cell::Bool(true));
            let (Cell::Binary(old_blob), Cell::Binary(new_blob)) = (&old[6], &new[6]) else {
                panic!("invalid registry blob")
            };
            assert_eq!(&old_blob[..24], &new_blob[..24]);
            assert_ne!(old[9], new[9]);
        }
    }
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&lab.0)).unwrap(),
        initial
    );
    let info = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("PATH", "")
        .args([
            "infobase",
            "config",
            "extension",
            "info",
            "--name=ТестРасширение",
        ])
        .arg(format!("--db-path={}", lab.0.display()))
        .output()
        .unwrap();
    assert!(
        info.status.success(),
        "{}",
        String::from_utf8_lossy(&info.stderr)
    );
    assert!(String::from_utf8_lossy(&info.stdout).contains("ТестПрофиль"));
}

#[test]
fn own_named_save_retains_active_cfe_graph_without_platform() {
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_dump::mssql_dump::cas::{CasHash, CasManifest};
    use ibcmd_schema::extension_registry::ExtensionRegistryLayout;
    let lab = setup("named-cfe", "applied");
    let before = fs::read(lab.0.join("1Cv8.1CD")).unwrap();
    let mut db = ibcmd_filedb::FileDb::open(&lab.0).unwrap();
    let registry = db.extension_registry_inventory().unwrap();
    let cas = db
        .config_rows("CONFIGCAS")
        .unwrap()
        .into_iter()
        .map(|row| {
            assert_eq!(row.part_no, 0);
            (row.file_name, row.binary)
        })
        .collect::<BTreeMap<_, _>>();
    drop(db);
    let save = |name: &str, path: &Path, active: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command
            .env("PATH", "")
            .args(["infobase", "config", "save", "--platform=8.3.27.2214"]);
        command
            .arg(format!("--db-path={}", lab.0.display()))
            .arg(format!("--extension={name}"));
        if active {
            command.arg("--db");
        }
        command.arg(path).output().unwrap()
    };
    for row in registry {
        let digest = &row.zipped_info
            [ExtensionRegistryLayout::MAGIC.len()..ExtensionRegistryLayout::PREFIX_BYTES];
        let hex = digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let packed = cas[&hex].clone();
        assert_eq!(CasHash::for_packed_bytes(&packed).to_hex(), hex);
        let manifest = CasManifest::decode(&packed).unwrap();
        let mut expected = BTreeMap::from([("configinfo".to_owned(), packed)]);
        for item in manifest.entries() {
            expected.insert(
                item.logical_name.clone(),
                cas[&item.content_hash.to_hex()].clone(),
            );
        }
        for active in [false, true] {
            let path = lab.0.join(format!("{}-{active}.cfe", row.name));
            let result = save(&row.name, &path, active);
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let output = fs::File::open(&path).unwrap();
            let limits = ResourceLimits::for_input_bytes(output.metadata().unwrap().len());
            let archive = decode_packed_archive(
                output,
                limits,
                StorageProfileId::parse("storage:test").unwrap(),
            )
            .unwrap();
            let (_, _, entries) = archive.into_parts();
            let actual = entries
                .into_iter()
                .map(|entry| entry.into_parts())
                .collect::<BTreeMap<_, _>>();
            assert_eq!(actual, expected);
            assert_eq!(fs::read(lab.0.join("1Cv8.1CD")).unwrap(), before);
            let published = fs::read(&path).unwrap();
            assert!(!save(&row.name, &path, active).status.success());
            assert_eq!(fs::read(&path).unwrap(), published);
        }
    }
    let absent = lab.0.join("absent.cfe");
    assert!(!save("Отсутствует", &absent, true).status.success());
    assert!(!absent.exists());
    assert_eq!(fs::read(lab.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn named_cfe_save_never_substitutes_prepared_or_wrong_profile_image() {
    for (state, profile) in [
        ("applied", "8.5.1.1529"),
        ("staged", "8.3.27.2214"),
        ("mixed", "8.3.27.2214"),
    ] {
        let lab = setup("named-cfe-refusal", state);
        let before = fs::read(lab.0.join("1Cv8.1CD")).unwrap();
        for stored in [false, true] {
            let output = lab.0.join("refused.cfe");
            let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
            command
                .env("PATH", "")
                .args(["infobase", "config", "save"])
                .arg(format!("--platform={profile}"))
                .arg(format!("--db-path={}", lab.0.display()))
                .arg("--extension=ТестРасширение");
            if stored {
                command.arg("--db");
            }
            let refused = command.arg(&output).output().unwrap();
            assert!(!refused.status.success(), "{state}/{stored}");
            let error = String::from_utf8_lossy(&refused.stderr);
            if state == "applied" {
                assert!(error.contains("requested source dialect"), "{error}");
            } else {
                assert!(
                    error.contains("prepared") || error.contains("unfinished"),
                    "{error}"
                );
            }
            assert!(!output.exists());
            assert_eq!(fs::read(lab.0.join("1Cv8.1CD")).unwrap(), before);
        }
    }
}
#[test]
fn named_extensions_match_native_in_active_and_prepared_states() {
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture().join("native-hashes.json")).unwrap()).unwrap();
    for state in ["staged", "applied", "mixed"] {
        let root = setup(&format!("native-{state}"), state);
        let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
        for (i, name) in ["ТестРасширение", "ДругоеРасширение"].iter().enumerate()
        {
            let output = root.0.join(format!("out-{i}"));
            let result = export(&root.0, name, &output);
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let actual = serde_json::to_value(hashes(&output)).unwrap();
            assert_eq!(actual, expected["cases"][state][name], "{state}/{name}");
            assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
        }
    }
}
#[test]
fn native_registry_queries_report_active_digest_in_prepared_and_applied_states() {
    // Exact native stdout on the already committed clean-room snapshots.
    let entry = |name: &str, hash: &str| {
        format!(
            concat!(
                "name                         : \"{}\"\n",
                "version                      : \n",
                "active                       : yes\n",
                "purpose                      : customization\n",
                "safe-mode                    : yes\n",
                "security-profile-name        : \n",
                "unsafe-action-protection     : yes\n",
                "used-in-distributed-infobase : no\n",
                "scope                        : infobase\n",
                "hash-sum                     : \"{}\"\n\n",
            ),
            name, hash
        )
    };
    let terminator = if cfg!(windows) { "\r\n" } else { "\n" };
    for state in ["staged", "applied", "mixed"] {
        let lab = setup("registry-query", state);
        let before = fs::read(lab.0.join("1Cv8.1CD")).unwrap();
        let names = ["ТестРасширение", "ДругоеРасширение"];
        let hashes = if state == "staged" {
            ["AAAAAAAAAAAAAAAAAAAAAAAAAAA="; 2]
        } else {
            [
                "srijN1vTXmQ5lqDQDucX8cN4Q5E=",
                "g/xg7NUgjxJuOXyvx4MH5BVWe8c=",
            ]
        };
        let query = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .env("PATH", "")
                .args(["infobase", "config", "extension"])
                .args(args)
                .arg(format!("--db-path={}", lab.0.display()))
                .output()
                .unwrap()
        };
        let listed = query(&["list"]);
        assert!(
            listed.status.success(),
            "{}",
            String::from_utf8_lossy(&listed.stderr)
        );
        assert_eq!(
            listed.stdout,
            format!(
                "{}{}{}",
                entry(names[0], hashes[0]),
                entry(names[1], hashes[1]),
                terminator
            )
            .as_bytes()
        );
        for (name, hash) in names.into_iter().zip(hashes) {
            let info = query(&["info", &format!("--name={name}")]);
            assert!(
                info.status.success(),
                "{}",
                String::from_utf8_lossy(&info.stderr)
            );
            assert_eq!(
                info.stdout,
                format!("{}{}", entry(name, hash), terminator).as_bytes()
            );
        }
        let missing = query(&["info", "--name=тестрасширение"]);
        assert_eq!(missing.status.code(), Some(1));
        assert!(missing.stdout.is_empty());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("'тестрасширение' не найдено"));
        assert_eq!(query(&["info"]).status.code(), Some(2));
        assert_eq!(
            query(&["list", "--name=ТестРасширение"]).status.code(),
            Some(2)
        );
        let repeated = query(&["list"]);
        assert_eq!(repeated.stdout, listed.stdout);
        assert_eq!(fs::read(lab.0.join("1Cv8.1CD")).unwrap(), before);
    }
}

#[test]
fn empty_and_corrupt_registry_do_not_become_partial_inventory() {
    let lab = Scratch(
        std::env::temp_dir().join(format!("file-extension-empty-{}", uuid::Uuid::new_v4())),
    );
    fs::create_dir(&lab.0).unwrap();
    let path = lab.0.join("1Cv8.1CD");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixture().parent().unwrap().join("ru-empty.1CD.gz")).unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::write(&path, &bytes).unwrap();
    let run = |root: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env("PATH", "")
            .args(["infobase", "config", "extension"])
            .args(args)
            .arg(format!("--db-path={}", root.display()))
            .output()
            .unwrap()
    };
    let empty = run(&lab.0, &["list"]);
    assert!(
        empty.status.success(),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    assert!(empty.stdout.is_empty());
    assert_eq!(
        run(&lab.0, &["info", "--name=Absent"]).status.code(),
        Some(1)
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);

    // Actual own-created modern platform control: no registry rows and no
    // source import are needed to test the ordinary empty list.
    let modern = lab.0.join("modern");
    let created = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("PATH", "")
        .args([
            "infobase",
            "create",
            "--platform=8.5.1.1529",
            "--create-database",
            "--locale=ru_RU",
        ])
        .arg(format!("--db-path={}", modern.display()))
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let modern_path = modern.join("1Cv8.1CD");
    let modern_before = fs::read(&modern_path).unwrap();
    let empty = run(&modern, &["list"]);
    assert!(empty.status.success() && empty.stdout.is_empty());
    assert_eq!(
        run(&modern, &["info", "--name=Absent"]).status.code(),
        Some(1)
    );
    assert_eq!(fs::read(&modern_path).unwrap(), modern_before);

    // A synthetic measured registry row on a genuinely own-created 8.5
    // physical file. This tests the nonempty modern reader without claiming
    // that extension installation/activation has been performed.
    use ibcmd_filedb::{Cell, Mutation, Timestamp};
    use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
    let mut registry_blob = L::MAGIC.to_vec();
    registry_blob.extend([7; L::DIGEST_BYTES]);
    let mut envelope = L::UNSAFE_DISABLED_HEADER.to_vec();
    envelope.resize(L::SAFE_MODE, 0);
    envelope.push(0x82);
    let security = "Профиль".encode_utf16().collect::<Vec<_>>();
    envelope.extend([L::UTF16_MARKER, security.len() as u8]);
    for unit in security {
        envelope.extend(unit.to_le_bytes());
    }
    envelope.extend([
        L::UTF8_MARKER,
        2,
        b'{',
        b'}',
        L::UTF8_MARKER,
        3,
        b'1',
        b'.',
        b'0',
        0x82,
        0x81,
        0x20,
    ]);
    registry_blob.extend(envelope);
    let reader = ibcmd_filedb::FileDb::open(&modern).unwrap();
    let row = reader
        .table("_EXTENSIONSINFO")
        .unwrap()
        .fields
        .iter()
        .map(|field| match field.name.as_str() {
            "_IDRREF" => Cell::Binary(vec![1; 16]),
            "_EXTENSIONORDER" => Cell::Number("1".into()),
            "_EXTNAME" => Cell::String("Современное".into()),
            "_UPDATETIME" => Cell::DateTime(Timestamp::new(2026, 1, 1, 0, 0, 0).unwrap()),
            "_EXTENSIONUSEPURPOSE" => Cell::Number("1".into()),
            "_EXTENSIONSCOPE" => Cell::Number("1".into()),
            "_EXTENSIONZIPPEDINFO" => Cell::Binary(registry_blob.clone()),
            "_MASTERNODE" => Cell::String(L::EMPTY_FILE_MASTER_NODE.into()),
            "_USEDINDISTRIBUTEDINFOBASE" => Cell::Bool(false),
            "_VERSION" => Cell::RowVersion([1; 16]),
            unknown => panic!("unclassified modern registry field: {unknown}"),
        })
        .collect::<Vec<_>>();
    drop(reader);
    ibcmd_filedb::open_for_write(&modern)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: "_EXTENSIONSINFO",
            rows: &[row],
        }])
        .unwrap();
    let indexed = ibcmd_filedb::FileDb::open(&modern)
        .unwrap()
        .verify_table_indexes("_EXTENSIONSINFO")
        .unwrap();
    assert_eq!(indexed, 1);
    let nonempty_before = fs::read(&modern_path).unwrap();
    let backup_before = fs::read(ibcmd_filedb::backup_file(&modern)).unwrap();
    let listed = run(&modern, &["list"]);
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let text = String::from_utf8(listed.stdout.clone()).unwrap();
    assert!(text.contains("name                         : \"Современное\""));
    assert!(text.contains("security-profile-name        : \"Профиль\""));
    assert!(text.contains("unsafe-action-protection     : no"));
    assert!(text.contains(&ibcmd_1c_text::encode_base64(&[7; L::DIGEST_BYTES])));
    assert_eq!(
        run(&modern, &["info", "--name=Современное"]).stdout,
        listed.stdout
    );
    assert_eq!(fs::read(&modern_path).unwrap(), nonempty_before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&modern)).unwrap(),
        backup_before
    );

    let corrupted = setup("registry-query-corrupt", "applied");
    let path = corrupted.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&path).unwrap();
    let magic = [0x43, 0xc2, 0x9a, 0x14];
    let position = bytes
        .windows(magic.len())
        .position(|value| value == magic)
        .unwrap();
    bytes[position] = 0xff;
    fs::write(&path, &bytes).unwrap();
    for args in [&["list"][..], &["info", "--name=ТестРасширение"][..]] {
        let refused = run(&corrupted.0, args);
        assert!(!refused.status.success());
        assert!(refused.stdout.is_empty());
        assert!(String::from_utf8_lossy(&refused.stderr).contains("magic"));
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

#[test]
fn missing_extension_does_not_publish_a_tree_or_change_the_database() {
    let root = setup("missing", "applied");
    let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let output = root.0.join("missing");
    let run = export(&root.0, "ОтсутствующееРасширение", &output);
    assert_eq!(
        run.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        String::from_utf8_lossy(&run.stderr)
            .contains("расширение ОтсутствующееРасширение не найдено")
    );
    assert!(!output.exists());
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn native_name_case_and_trailing_spaces_select_the_same_extension() {
    let root = setup("name-spelling", "applied");
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture().join("native-hashes.json")).unwrap()).unwrap();
    for (i, name) in ["тестрасширение", "ТестРасширение "].iter().enumerate()
    {
        let out = root.0.join(format!("spelling-{i}"));
        let run = export(&root.0, name, &out);
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            serde_json::to_value(hashes(&out)).unwrap(),
            expected["cases"]["applied"]["ТестРасширение"]
        );
    }
}

#[test]
fn corrupt_cas_and_unknown_registry_fail_before_publication() {
    for kind in [
        "missing-cas",
        "bad-digest",
        "registry-layout",
        "registry-envelope",
    ] {
        let root = setup(kind, "applied");
        let file = root.0.join("1Cv8.1CD");
        if kind == "missing-cas" || kind == "bad-digest" {
            let rows = ibcmd_filedb::FileDb::open(&root.0)
                .unwrap()
                .config_rows("CONFIGCAS")
                .unwrap();
            let mut bytes = fs::read(&file).unwrap();
            if kind == "missing-cas" {
                let needle: Vec<u8> = rows[0]
                    .file_name
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                let at = bytes
                    .windows(needle.len())
                    .position(|v| v == needle)
                    .unwrap();
                bytes[at] = if bytes[at] == b'f' { b'e' } else { b'f' };
            } else {
                let needle = &rows[0].binary[..16];
                let at = bytes
                    .windows(needle.len())
                    .position(|v| v == needle)
                    .unwrap();
                bytes[at] ^= 1;
            }
            fs::write(&file, bytes).unwrap();
        } else {
            let mut bytes = fs::read(&file).unwrap();
            let needle: &[u8] = if kind == "registry-layout" {
                b"_EXTNAME"
            } else {
                &[0x43, 0xc2, 0x9a, 0x14]
            };
            let at = bytes
                .windows(needle.len())
                .position(|v| v == needle)
                .unwrap();
            bytes[at] ^= 1;
            fs::write(&file, bytes).unwrap();
        }
        let before = fs::read(&file).unwrap();
        let out = root.0.join("rejected");
        let result = export(&root.0, "ТестРасширение", &out);
        assert!(!result.status.success(), "{kind}");
        assert!(!out.exists(), "{kind}");
        assert_eq!(fs::read(&file).unwrap(), before, "{kind}");
        assert!(
            !fs::read_dir(&root.0).unwrap().map(Result::unwrap).any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with(".ibcmd-rs-extension-export-"))
        );
    }
}

#[test]
fn incomplete_staging_is_not_replaced_by_the_active_image() {
    let root = setup("incomplete", "staged");
    let rows = ibcmd_filedb::FileDb::open(&root.0)
        .unwrap()
        .config_rows("CONFIGCASSAVE")
        .unwrap();
    let row = rows
        .iter()
        .find(|r| r.file_name.ends_with("__configinfo"))
        .unwrap();
    let needle: Vec<u8> = row
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut bytes = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let at = bytes
        .windows(needle.len())
        .position(|v| v == needle)
        .unwrap();
    // Preserve the physical record size while removing the required root name.
    bytes[at + needle.len() - 2] ^= 1;
    fs::write(root.0.join("1Cv8.1CD"), bytes).unwrap();
    let before = fs::read(root.0.join("1Cv8.1CD")).unwrap();
    let out = root.0.join("out");
    let run = export(&root.0, "ТестРасширение", &out);
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("configinfo"));
    assert!(!out.exists());
    assert_eq!(fs::read(root.0.join("1Cv8.1CD")).unwrap(), before);
}

#[test]
fn output_contents_and_incremental_refusals_are_preserved() {
    let root = setup("output", "applied");
    let out = root.0.join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("keep"), b"original").unwrap();
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(!result.status.success());
    assert_eq!(fs::read(out.join("keep")).unwrap(), b"original");
    for option in ["--sync", "--base=missing.xml"] {
        let output = root.0.join(option.replace(['=', '/'], "_"));
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["infobase", "config", "export", "--platform=8.3.27", option])
            .arg(format!("--db-path={}", root.0.display()))
            .arg("--extension=ТестРасширение")
            .arg(&output)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!output.exists());
    }
}

#[test]
fn a_staged_record_not_classified_by_the_manifest_is_refused() {
    let root = setup("unclassified", "staged");
    let rows = ibcmd_filedb::FileDb::open(&root.0)
        .unwrap()
        .config_rows("CONFIGCASSAVE")
        .unwrap();
    let row = rows
        .iter()
        .find(|r| !r.file_name.ends_with("__configinfo"))
        .unwrap();
    let needle: Vec<u8> = row
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let file = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&file).unwrap();
    let at = bytes
        .windows(needle.len())
        .position(|v| v == needle)
        .unwrap();
    let logical_offset = row.file_name.find("__").unwrap() + 2;
    bytes[at + logical_offset * 2] ^= 1;
    fs::write(&file, bytes).unwrap();
    let out = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(!result.status.success());
    assert!(!out.exists());
    assert!(String::from_utf8_lossy(&result.stderr).contains("not classified"));
}

#[cfg(unix)]
#[test]
fn output_symlinks_are_refused_without_writing_the_target() {
    let root = setup("symlink", "applied");
    let target = root.0.join("target");
    fs::create_dir(&target).unwrap();
    let link = root.0.join("linked");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let result = export(&root.0, "ТестРасширение", &link);
    assert!(!result.status.success());
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    assert!(link.is_symlink());
}

#[test]
fn an_oversized_physical_part_number_cannot_wrap_into_part_zero() {
    let root = setup("part-range", "applied");
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    let rows = db.config_rows("CONFIGCAS").unwrap();
    let table = db.table("CONFIGCAS").unwrap();
    let part_offset = 1 + table
        .fields
        .iter()
        .take_while(|f| f.name != "PARTNO")
        .map(ibcmd_filedb::Field::size)
        .sum::<usize>();
    let needle: Vec<u8> = rows[0]
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    drop(db);
    let file = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&file).unwrap();
    let text_at = bytes
        .windows(needle.len())
        .position(|v| v == needle)
        .unwrap();
    // The free flag and NVC character count precede the first UTF-16 unit.
    let record_at = text_at - 1 - std::mem::size_of::<u16>();
    // N(10): positive 4294967296, one past u32::MAX; formerly cast to zero.
    bytes[record_at + part_offset..record_at + part_offset + 6]
        .copy_from_slice(&[0x14, 0x29, 0x49, 0x67, 0x29, 0x60]);
    fs::write(&file, bytes).unwrap();
    let before = fs::read(&file).unwrap();
    let out = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(
        !result.status.success(),
        "an invalid physical part was published"
    );
    assert!(!out.exists());
    assert_eq!(fs::read(&file).unwrap(), before);
}

#[test]
fn unknown_staging_record_flags_cannot_hide_a_prepared_image() {
    let root = setup("unknown-staging-flag", "mixed");
    let file = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&file).unwrap();
    let rows = ibcmd_filedb::FileDb::open(&root.0)
        .unwrap()
        .config_rows("CONFIGCASSAVE")
        .unwrap();
    assert!(!rows.is_empty());
    for row in rows {
        let needle: Vec<_> = row
            .file_name
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let positions: Vec<_> = bytes
            .windows(needle.len())
            .enumerate()
            .filter(|(at, value)| *at >= 3 && *value == needle && bytes[*at - 3] == 0)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(positions.len(), 1);
        let record_start = positions[0] - 3;
        assert_eq!(bytes[record_start], 0);
        bytes[record_start] = 0xff;
    }
    fs::write(&file, &bytes).unwrap();
    let output = root.0.join("unknown-flag");
    let result = export(&root.0, "ТестРасширение", &output);
    assert!(
        !result.status.success(),
        "a corrupt prepared image fell back to active"
    );
    assert!(!output.exists());
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
fn unmeasured_config_field_precision_and_collation_are_refused() {
    for (tag, from, to) in [
        (
            "part-precision",
            r#"{"PARTNO","N",0,10,0,"CS"}"#,
            r#"{"PARTNO","N",0,10,1,"CS"}"#,
        ),
        (
            "size-precision",
            r#"{"DATASIZE","N",0,20,0,"CS"}"#,
            r#"{"DATASIZE","N",0,20,1,"CS"}"#,
        ),
        (
            "name-collation",
            r#"{"FILENAME","NVC",0,128,0,"CI"}"#,
            r#"{"FILENAME","NVC",0,128,0,"CS"}"#,
        ),
        (
            "part-collation",
            r#"{"PARTNO","N",0,10,0,"CS"}"#,
            r#"{"PARTNO","N",0,10,0,"CI"}"#,
        ),
    ] {
        let root = setup(tag, "applied");
        let file = root.0.join("1Cv8.1CD");
        let mut bytes = fs::read(&file).unwrap();
        assert_eq!(from.len(), to.len());
        let offsets: Vec<_> = bytes
            .windows(from.len())
            .enumerate()
            .filter(|(_, value)| *value == from.as_bytes())
            .map(|(at, _)| at)
            .collect();
        assert!(!offsets.is_empty());
        for at in offsets {
            bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
        }
        fs::write(&file, &bytes).unwrap();
        let output = root.0.join("unknown-profile");
        let result = export(&root.0, "ТестРасширение", &output);
        assert!(
            !result.status.success(),
            "unmeasured {tag} profile was published"
        );
        assert!(!output.exists());
        assert_eq!(fs::read(file).unwrap(), bytes);
    }
}

#[test]
fn unmeasured_cas_attributes_refuse_before_publication() {
    let root = setup("cas-attributes", "applied");
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    let row = db.config_rows("CONFIGCAS").unwrap().remove(0);
    let table = db.table("CONFIGCAS").unwrap();
    let offset = 1 + table
        .fields
        .iter()
        .take_while(|f| f.name != "ATTRIBUTES")
        .map(ibcmd_filedb::Field::size)
        .sum::<usize>();
    let needle: Vec<_> = row
        .file_name
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    drop(db);
    let path = root.0.join("1Cv8.1CD");
    let mut bytes = fs::read(&path).unwrap();
    let positions: Vec<_> = bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(at, v)| *at >= 3 && **v == needle && bytes[*at - 3] == 0)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(positions.len(), 1);
    let record = positions[0] - 3;
    // N(5), positive one instead of the measured zero.
    bytes[record + offset..record + offset + 3].copy_from_slice(&[0x10, 0, 1]);
    fs::write(&path, &bytes).unwrap();
    let out = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &out);
    assert!(
        !result.status.success(),
        "unmeasured CAS Attributes were published"
    );
    assert!(!out.exists());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn unknown_main_configuration_preparation_refuses_extension_publication() {
    let root = setup("main-prepared", "applied");
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
    let main = db.table("CONFIG").unwrap();
    let stage = db.table("CONFIGSAVE").unwrap();
    let old = format!(
        "{{\"Files\",{},{},{}}}",
        stage.records_page, stage.blob_page, stage.index_page
    );
    let replacement = format!(
        "{{\"Files\",{:02},{:02},{:02}}}",
        main.records_page, main.blob_page, main.index_page
    );
    assert_eq!(old.len(), replacement.len());
    drop(db);
    let path = root.0.join("1Cv8.1CD");
    let mut before = fs::read(&path).unwrap();
    let positions: Vec<_> = before
        .windows(old.len())
        .enumerate()
        .filter_map(|(i, bytes)| (bytes == old.as_bytes()).then_some(i))
        .collect();
    assert_eq!(positions.len(), 1);
    // Reuse valid CONFIG objects under the identical CONFIGSAVE schema. This
    // creates a nonempty, unclassified main stage without invoking a writer.
    before[positions[0]..positions[0] + old.len()].copy_from_slice(replacement.as_bytes());
    fs::write(&path, &before).unwrap();
    let mut db = ibcmd_filedb::FileDb::open(&root.0).unwrap();
    assert!(!db.config_rows("CONFIGSAVE").unwrap().is_empty());
    drop(db);
    let output = root.0.join("out");
    let result = export(&root.0, "ТестРасширение", &output);
    assert!(
        !result.status.success(),
        "an unmeasured prepared main configuration was ignored"
    );
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(error.contains("finish or repeat the main apply"), "{error}");
    assert!(!output.exists());
    assert_eq!(fs::read(path).unwrap(), before);
}
