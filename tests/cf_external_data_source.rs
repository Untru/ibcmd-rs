//! Generated public CF routes for #435. No foreign fixture or platform oracle.
//! Enum codes and XML2.21 are source compatibility tests, not native acceptance.

mod generated {
    use ibcmd_rs as product;
    include!("common/eds_generated.rs");
}

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use ibcmd_rs::cli::InfobaseConfigSourceVersion;
use ibcmd_rs::{
    metadata_model::{brace::parse_row, export::configuration_objects},
    mssql::base_free_cf::base_free_entries,
};

struct Tree(PathBuf);
impl Tree {
    fn new() -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "ibcmd-generated-eds435-{}-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn sources(&self, version: &str, mode: &str) -> PathBuf {
        let root = self.0.join("input");
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("ExternalDataSources")).unwrap();
        fs::create_dir(root.join("ScheduledJobs")).unwrap();
        fs::create_dir(root.join("CommonModules")).unwrap();
        fs::write(
            root.join("Configuration.xml"),
            generated::configuration(version).replace(
                "<ChildObjects>",
                "<ChildObjects><CommonModule>Handler435</CommonModule>",
            ),
        )
        .unwrap();
        fs::write(
            root.join("ExternalDataSources/Source435.xml"),
            generated::external_data_source(version, mode, [2, 0, 1]),
        )
        .unwrap();
        fs::write(
            root.join("ScheduledJobs/Job435.xml"),
            generated::scheduled_job(version).replace(
                "<MethodName/>",
                "<MethodName>CommonModule.Handler435.Run</MethodName>",
            ),
        )
        .unwrap();
        fs::write(
            root.join("CommonModules/Handler435.xml"),
            generated::handler_module(version),
        )
        .unwrap();
        root
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn platform_free_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command.env("PATH", "");
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if ["IBCMD_", "V8", "ONEC", "JAVA_", "JDK_", "EDT_"]
            .iter()
            .any(|prefix| name.starts_with(*prefix))
        {
            command.env_remove(key);
        }
    }
    command
}

fn bootstrap(source: &Path, cf: &Path, version: &str) -> std::process::Output {
    let platform = if version == "2.20" {
        "8.3.27.2214"
    } else {
        "8.5.1.1529"
    };
    platform_free_command()
        .args(["cf", "bootstrap", "--base-free", "--platform", platform])
        .arg(source)
        .arg(cf)
        .output()
        .unwrap()
}
fn export(cf: &Path, source: &Path, version: &str, strict: bool) -> std::process::Output {
    let mut command = platform_free_command();
    command.args(["cf", "export", "--source-version", version]);
    if strict {
        command.args(["--fail-on-opaque", "--index"]);
    }
    command.arg(cf).arg(source).output().unwrap()
}
fn compatibility_export(cf: &Path, source: &Path, version: &str) {
    let output = export(cf, source, version, false);
    succeeded(&output);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ok"], true, "{report}");
    let storage = &report["export"]["storage"];
    assert_eq!(storage["failed"], 0, "{report}");
    let entries = storage["entries"].as_array().unwrap();
    let mut opaque = 0;
    for entry in entries {
        let name = entry["logical_name"].as_str().unwrap();
        match entry["disposition"].as_str().unwrap() {
            "opaque" => {
                assert!(
                    ["root", "version", "versions"].contains(&name),
                    "unexpected opaque metadata: {entry}"
                );
                opaque += 1;
            }
            "supported" => {}
            other => panic!("unexpected disposition {other}: {entry}"),
        }
    }
    assert_eq!(storage["opaque"].as_u64().unwrap(), opaque);
    for id in [
        generated::CONFIGURATION_UUID,
        generated::OBJECT_UUID,
        generated::JOB_UUID,
        generated::MODULE_UUID,
    ] {
        let item = entries
            .iter()
            .find(|entry| entry["logical_name"] == id)
            .unwrap();
        assert_eq!(item["disposition"], "supported", "{item}");
    }
}
fn succeeded(output: &std::process::Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
fn version(value: &str) -> InfobaseConfigSourceVersion {
    if value == "2.20" {
        InfobaseConfigSourceVersion::V2_20
    } else {
        InfobaseConfigSourceVersion::V2_21
    }
}

#[test]
fn nested_eds_table_cube_managed_form_source_compiles_and_reads_back_on_both_profiles() {
    use ibcmd_compiler_families::compiler::families::assets::{
        SourceAssetRegistry, SourceAssetRole,
    };
    use ibcmd_metadata_model::metadata_model::{
        external_data_source_children::owned_source_members, xml::MetadataXml,
    };
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        descriptor::{OwnedFormEnvelope, owned_form_record_with_envelope},
    };

    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    const EDS: &str = "CovNestedEDS_Full";
    const FORM_DONOR: &str = "Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml";
    const BODY_DONOR: &str = "CommonForms/CovBoundButtonCheck_true/Ext/Form.xml";
    const FORMS: [(&str, &str, &str, &str); 2] = [
        (
            "Table",
            "Tables/CovTable",
            "ProbeTableForm",
            "e16a0000-0000-4000-8000-000000000011",
        ),
        (
            "Cube",
            "Cubes/CovCube",
            "ProbeCubeForm",
            "e16a0000-0000-4000-8000-000000000012",
        ),
    ];
    let write = |root: &Path, relative: &str, bytes: &[u8]| {
        let file = root.join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    };
    for (dialect, profile, empty) in [
        ("2.20", "8.3.27.2214", "empty-xml-8.3.27"),
        ("2.21", "8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let fixture = repository.join(format!(
            "tests/fixtures/1c-fixtures/coverage/{profile}/combined/native"
        ));
        let empty = repository.join(format!("tests/fixtures/file-infobase/{empty}"));
        let tree = Tree::new();
        let source = tree.0.join("source");
        fs::create_dir(&source).unwrap();
        let root = fs::read_to_string(empty.join("Configuration.xml")).unwrap();
        assert_eq!(root.matches("</ChildObjects>").count(), 1);
        write(
            &source,
            "Configuration.xml",
            root.replace(
                "</ChildObjects>",
                &format!("<ExternalDataSource>{EDS}</ExternalDataSource></ChildObjects>"),
            )
            .as_bytes(),
        );
        for language in fs::read_dir(empty.join("Languages")).unwrap() {
            let language = language.unwrap();
            let relative = format!("Languages/{}", language.file_name().to_string_lossy());
            write(&source, &relative, &fs::read(language.path()).unwrap());
        }
        for relative in [
            format!("ExternalDataSources/{EDS}.xml"),
            format!(
                "ExternalDataSources/{EDS}/Cubes/CovCube/DimensionTables/CovDimensionTable.xml"
            ),
        ] {
            write(
                &source,
                &relative,
                &fs::read(fixture.join(&relative)).unwrap(),
            );
        }
        let donor = fs::read_to_string(fixture.join(FORM_DONOR)).unwrap();
        let donor_id = MetadataXml::parse(donor.as_bytes())
            .unwrap()
            .object()
            .unwrap()
            .attr("uuid")
            .unwrap()
            .to_owned();
        let body = fs::read(fixture.join(BODY_DONOR)).unwrap();
        let mut ids = Vec::new();
        for (kind, owner, name, form_id) in FORMS {
            let relative = format!("ExternalDataSources/{EDS}/{owner}.xml");
            let xml = fs::read_to_string(fixture.join(&relative)).unwrap();
            assert_eq!(xml.matches("</ChildObjects>").count(), 1);
            let owner_id = MetadataXml::parse(xml.as_bytes())
                .unwrap()
                .object()
                .unwrap()
                .attr("uuid")
                .unwrap()
                .to_owned();
            write(
                &source,
                &relative,
                xml.replace(
                    "</ChildObjects>",
                    &format!("<Form>{name}</Form></ChildObjects>"),
                )
                .as_bytes(),
            );
            let form = format!("ExternalDataSources/{EDS}/{owner}/Forms/{name}");
            write(
                &source,
                &format!("{form}.xml"),
                donor
                    .replace(&donor_id, form_id)
                    .replace("CovOwnedScalarButtonCheck_true", name)
                    .as_bytes(),
            );
            write(&source, &format!("{form}/Ext/Form.xml"), &body);
            ids.push((kind, owner_id, form_id, form));
        }
        let entries = base_free_entries(&source, version(dialect)).unwrap();
        for (kind, owner, id, _) in &ids {
            let owner = inflate_complete_row(&entries[owner]).unwrap();
            let members = owned_source_members(kind, std::str::from_utf8(&owner).unwrap()).unwrap();
            assert_eq!(members, [("Form", id.to_string())]);
            let form = parse_row(&inflate_complete_row(&entries[*id]).unwrap()).unwrap();
            assert!(owned_form_record_with_envelope(&form, OwnedFormEnvelope::Direct).is_ok());
            let suffix = SourceAssetRegistry
                .route("Form", SourceAssetRole::FormModule)
                .unwrap()
                .suffix();
            assert!(entries.contains_key(&format!("{id}{suffix}")));
        }
        let cf = tree.0.join("generated.cf");
        let restored = tree.0.join("restored");
        succeeded(&bootstrap(&source, &cf, dialect));
        // Compare complete own output for both separately named forms; a
        // source/CF compiler receipt is not service or native-apply evidence.
        let output = export(&cf, &restored, dialect, false);
        succeeded(&output);
        for (_, _, _, form) in &ids {
            assert!(restored.join(format!("{form}.xml")).is_file());
            assert!(restored.join(format!("{form}/Ext/Form.xml")).is_file());
        }
        let rebuilt = base_free_entries(&restored, version(dialect)).unwrap();
        for (_, owner, id, _) in &ids {
            for key in [owner.as_str(), *id] {
                assert_eq!(
                    inflate_complete_row(&entries[key]).unwrap(),
                    inflate_complete_row(&rebuilt[key]).unwrap(),
                    "{profile}: descriptor source/CF inverse"
                );
            }
            let suffix = SourceAssetRegistry
                .route("Form", SourceAssetRole::FormModule)
                .unwrap()
                .suffix();
            let key = format!("{id}{suffix}");
            assert_eq!(
                inflate_complete_row(&entries[&key]).unwrap(),
                inflate_complete_row(&rebuilt[&key]).unwrap(),
                "{profile}: Form body inverse"
            );
        }

        // Initial own publication must consume the real nested Form rows,
        // not just compile a CF that cannot be applied to an infobase.
        // This test retains no database or source tree after the cycle.
        for (verb, ingress) in [("import", &source), ("load", &cf)] {
            let db_tree = Tree::new();
            let db = db_tree.0.join("file-db");
            fs::create_dir(&db).unwrap();
            let run = |args: Vec<std::ffi::OsString>| {
                platform_free_command()
                    .arg("infobase")
                    .args(args)
                    .arg(format!("--db-path={}", db.display()))
                    .arg(format!("--platform={profile}"))
                    .output()
                    .unwrap()
            };
            succeeded(&run(vec![
                "create".into(),
                "--create-database".into(),
                "--locale=en_US".into(),
            ]));
            succeeded(&run(vec![
                "config".into(),
                verb.into(),
                ingress.as_os_str().to_owned(),
            ]));
            let apply = || {
                run(vec![
                    "config".into(),
                    "apply".into(),
                    "--dynamic=disable".into(),
                    "--force".into(),
                ])
            };
            succeeded(&apply());
            let file_export = db_tree.0.join("file-export");
            succeeded(&run(vec![
                "config".into(),
                "export".into(),
                file_export.as_os_str().to_owned(),
            ]));
            assert!(file_export.join("ConfigDumpInfo.xml").is_file());
            let file_entries = base_free_entries(&file_export, version(dialect)).unwrap();
            for (_, owner, id, form) in &ids {
                assert_eq!(
                    fs::read(file_export.join(format!("{form}.xml"))).unwrap(),
                    fs::read(restored.join(format!("{form}.xml"))).unwrap(),
                );
                assert_eq!(
                    fs::read(file_export.join(format!("{form}/Ext/Form.xml"))).unwrap(),
                    fs::read(restored.join(format!("{form}/Ext/Form.xml"))).unwrap(),
                );
                let body = format!("{id}.0");
                for key in [owner.as_str(), *id, body.as_str()] {
                    assert_eq!(
                        inflate_complete_row(&entries[key]).unwrap(),
                        inflate_complete_row(&file_entries[key]).unwrap(),
                        "{profile}: File {verb} publication and export inverse {key}",
                    );
                }
            }
            let applied = fs::read(db.join("1Cv8.1CD")).unwrap();
            succeeded(&apply());
            assert_eq!(
                applied,
                fs::read(db.join("1Cv8.1CD")).unwrap(),
                "{profile}: repeated apply after {verb}"
            );

            let tree_bytes = |root: &Path| {
                walkdir::WalkDir::new(root)
                    .into_iter()
                    .map(Result::unwrap)
                    .filter(|entry| entry.file_type().is_file())
                    .filter_map(|entry| {
                        let relative = entry.path().strip_prefix(root).unwrap().to_path_buf();
                        (relative != Path::new("ConfigDumpInfo.xml"))
                            .then(|| (relative, fs::read(entry.path()).unwrap()))
                    })
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            // Independently edit the body, descriptor, remove/recreate the
            // optional body, and remove/reintroduce both declared leaves.
            let original = tree_bytes(&file_export);
            let mut body_edit = original.clone();
            let mut descriptor_edit = original.clone();
            let mut bodyless = original.clone();
            let mut without_forms = original.clone();
            let replace = |bytes: &[u8], from: &str, to: &str| {
                let xml = std::str::from_utf8(bytes).unwrap();
                assert_eq!(xml.matches(from).count(), 1, "{from}");
                xml.replace(from, to).into_bytes()
            };
            for (_, _, _, form) in &ids {
                let path = Path::new(form);
                let descriptor = path.with_extension("xml");
                let body = path.join("Ext/Form.xml");
                let changed_body = replace(&original[&body], "\t\t\t<Check>true</Check>\r\n", "");
                body_edit.insert(body.clone(), changed_body.clone());
                descriptor_edit.insert(body.clone(), changed_body);
                descriptor_edit.insert(
                    descriptor.clone(),
                    replace(
                        &original[&descriptor],
                        "<IncludeHelpInContents>false",
                        "<IncludeHelpInContents>true",
                    ),
                );
                bodyless.remove(&body).unwrap();
                without_forms.retain(|name, _| name != &descriptor && !name.starts_with(path));
                let parent = path
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .with_extension("xml");
                let declaration = format!(
                    "<Form>{}</Form>",
                    path.file_name().unwrap().to_str().unwrap()
                );
                let xml = std::str::from_utf8(&original[&parent]).unwrap();
                assert_eq!(xml.matches(&declaration).count(), 1);
                without_forms.insert(
                    parent,
                    xml.split_inclusive('\n')
                        .filter(|line| line.trim() != declaration)
                        .collect::<String>()
                        .into_bytes(),
                );
            }
            for (label, expected) in [
                ("edit-body", &body_edit),
                ("edit-descriptor", &descriptor_edit),
                ("restore", &original),
                ("bodyless", &bodyless),
                ("restore-body", &original),
                ("remove", &without_forms),
                ("readd", &original),
            ] {
                let state = Tree::new();
                let input = state.0.join("input");
                for (relative, bytes) in expected {
                    write(&input, relative.to_str().unwrap(), bytes);
                }
                succeeded(&run(vec![
                    "config".into(),
                    "import".into(),
                    input.as_os_str().to_owned(),
                ]));
                succeeded(&apply());
                let output = state.0.join("output");
                succeeded(&run(vec![
                    "config".into(),
                    "export".into(),
                    output.as_os_str().to_owned(),
                ]));
                assert_eq!(
                    tree_bytes(&output),
                    *expected,
                    "{profile}/{verb}/{label}: complete retained nested Form source"
                );
                let restored_file = fs::read(db.join("1Cv8.1CD")).unwrap();
                succeeded(&apply());
                assert_eq!(
                    restored_file,
                    fs::read(db.join("1Cv8.1CD")).unwrap(),
                    "{profile}/{verb}/{label}: repeat"
                );
                let disposed_state = state.0.clone();
                drop(state);
                assert!(!disposed_state.exists(), "EDS state scratch not removed");
            }
            let disposed_db = db_tree.0.clone();
            drop(db_tree);
            assert!(
                !disposed_db.exists(),
                "owned File case scratch was not removed"
            );
        }
        let disposed = tree.0.clone();
        drop(tree);
        assert!(!disposed.exists(), "owned EDS test scratch was not removed");
    }
}

#[test]
fn public_base_free_bootstrap_exports_all_eds_types_and_rebuilds_them_both_profiles() {
    for dialect in ["2.20", "2.21"] {
        for mode in ["Automatic", "Managed", "AutomaticAndManaged"] {
            let tree = Tree::new();
            let source = tree.sources(dialect, mode);
            let cf = tree.0.join("generated.cf");
            let exported = tree.0.join("exported");
            let result = bootstrap(&source, &cf, dialect);
            succeeded(&result);
            let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(report["source_version"], dialect);
            compatibility_export(&cf, &exported, dialect);
            let root_xml = fs::read_to_string(exported.join("Configuration.xml")).unwrap();
            assert!(root_xml.contains("<ExternalDataSource>Source435</ExternalDataSource>"));
            assert!(root_xml.contains("<CommonModule>Handler435</CommonModule>"));
            assert!(root_xml.contains("<ScheduledJob>Job435</ScheduledJob>"));
            let path = exported.join("ExternalDataSources/Source435.xml");
            let xml = fs::read_to_string(&path).unwrap();
            assert!(xml.contains(&format!(
                "<ExternalDataSource uuid=\"{}\">",
                generated::OBJECT_UUID
            )));
            assert_eq!(xml.matches("<xr:GeneratedType ").count(), 3);
            for ((type_id, value_id), category) in
                generated::PAIRS
                    .iter()
                    .zip(["Manager", "TablesManager", "CubesManager"])
            {
                assert!(xml.contains(&format!("category=\"{category}\"")));
                assert!(xml.contains(&format!("<xr:TypeId>{type_id}</xr:TypeId>")));
                assert!(xml.contains(&format!("<xr:ValueId>{value_id}</xr:ValueId>")));
            }
            assert!(xml.contains(&format!(
                "<DataLockControlMode>{mode}</DataLockControlMode>"
            )));
            assert!(xml.contains("<ChildObjects/>"));
            assert!(xml.contains("line1\nquoted \"text\""));
            assert!(exported.join("ScheduledJobs/Job435.xml").is_file());
            let job = fs::read_to_string(exported.join("ScheduledJobs/Job435.xml")).unwrap();
            assert!(job.contains("<MethodName>CommonModule.Handler435.Run</MethodName>"));
            assert!(exported.join("CommonModules/Handler435.xml").is_file());
            assert!(!exported.join("SettingsStorages/Source435.xml").exists());
            assert!(!exported.join("ScheduledJobs/Source435.xml").exists());
            let second = tree.0.join("second.cf");
            let twice = tree.0.join("twice");
            succeeded(&bootstrap(&exported, &second, dialect));
            compatibility_export(&second, &twice, dialect);
            let rebuilt_root = fs::read_to_string(twice.join("Configuration.xml")).unwrap();
            assert!(rebuilt_root.contains("<ExternalDataSource>Source435</ExternalDataSource>"));
            assert_eq!(
                fs::read(&path).unwrap(),
                fs::read(twice.join("ExternalDataSources/Source435.xml")).unwrap()
            );
        }
    }
}

#[test]
fn strict_public_export_refuses_structural_opaque_without_publishing_an_index() {
    let tree = Tree::new();
    let source = tree.sources("2.20", "Automatic");
    let cf = tree.0.join("strict.cf");
    succeeded(&bootstrap(&source, &cf, "2.20"));
    let target = tree.0.join("strict-refused");
    let output = export(&cf, &target, "2.20", true);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["ok"], false, "{report}");
    assert_eq!(report["export"]["storage"]["failed"], 0, "{report}");
    assert!(report["export"]["storage"]["opaque"].as_u64().unwrap() > 0);
    assert!(
        report["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|error| error["code"] == "opaque_export_refused")
    );
    assert!(
        !target.join(".ibcmd/index.tsv").exists(),
        "strict refusal must not certify an export index"
    );
}

#[test]
fn generated_root_binary_section_keeps_declared_eds_uuid_separate_from_job() {
    for dialect in ["2.20", "2.21"] {
        let tree = Tree::new();
        let source = tree.sources(dialect, "Automatic");
        let entries = base_free_entries(&source, version(dialect)).unwrap();
        let mut plain = Vec::new();
        flate2::read::DeflateDecoder::new(
            entries
                .get(generated::CONFIGURATION_UUID)
                .unwrap()
                .as_slice(),
        )
        .read_to_end(&mut plain)
        .unwrap();
        let objects = configuration_objects(&parse_row(&plain).unwrap()).unwrap();
        assert!(objects.contains(&("ExternalDataSource".into(), generated::OBJECT_UUID.into())));
        assert!(objects.contains(&("ScheduledJob".into(), generated::JOB_UUID.into())));
        assert!(objects.contains(&("CommonModule".into(), generated::MODULE_UUID.into())));
        assert_eq!(objects.len(), 3);
        assert!(entries.contains_key(generated::OBJECT_UUID));
        assert!(entries.contains_key(generated::JOB_UUID));
        assert_eq!(generated::NAME, "Source435");
    }
}

#[test]
fn public_bootstrap_refuses_wrong_category_unknown_property_and_nonempty_eds_without_publication() {
    for mutation in ["duplicate-category", "future-property", "nonempty"] {
        let tree = Tree::new();
        let root = tree.sources("2.20", "Automatic");
        let file = root.join("ExternalDataSources/Source435.xml");
        let xml = fs::read_to_string(&file).unwrap();
        let changed = match mutation {
            "duplicate-category" => {
                xml.replace("category=\"CubesManager\"", "category=\"TablesManager\"")
            }
            "future-property" => xml.replace(
                "</Properties>",
                "<Future>do not discard</Future></Properties>",
            ),
            _ => xml.replace(
                "<ChildObjects/>",
                "<ChildObjects><Table>Missing</Table></ChildObjects>",
            ),
        };
        fs::write(&file, changed).unwrap();
        let cf = tree.0.join("refused.cf");
        let result = bootstrap(&root, &cf, "2.20");
        assert!(!result.status.success(), "{mutation}");
        let report: serde_json::Value =
            serde_json::from_slice(&result.stderr).unwrap_or_else(|_| {
                panic!(
                    "non-product refusal: {}",
                    String::from_utf8_lossy(&result.stderr)
                )
            });
        assert_eq!(report["ok"], false);
        assert_eq!(report["storage_entries"], 0);
        assert!(report["publication"].is_null());
        assert_eq!(report["errors"][0]["code"], "base_free_compile_failed");
        assert!(
            report["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("ExternalDataSource")
        );
        assert!(!cf.exists(), "{mutation} must refuse before publication");
    }
}
