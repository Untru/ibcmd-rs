use super::{coverage_paths, decode_base64};
use crate::coverage_compare::TempDirectory;
use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance};
use ibcmd_rs::metadata_model::xml::parse_element_tree;
use ibcmd_rs::mssql_extension_restructure::plan_from_source_trees_for_profile;
use ibcmd_rs::mssql_platform_profile::MssqlNativePlatformProfile;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn read_cfe(path: &Path) -> ibcmd_cf::archive::CfArchive {
    let packed = fs::read(path).unwrap();
    decode_archive_uniform(
        std::io::Cursor::new(&packed),
        ResourceLimits::for_input_bytes(packed.len() as u64),
        StorageProfileId::parse("storage:cf-cli").unwrap(),
        StorageProvenance::new("versioned CFE").unwrap(),
        PayloadEncoding::RawDeflate,
    )
    .unwrap()
}

#[test]
fn generated_extension_transitions() {
    for platform in ["8.3.27.2214", "8.5.1.1150"] {
        let scratch = TempDirectory::new();
        let work = scratch.0.join("pairs");
        let output = Command::new(if cfg!(windows) { "python" } else { "python3" })
            .args([
                "-B",
                "tools/coverage/check_extension_transitions.py",
                env!("CARGO_BIN_EXE_ibcmd-rs"),
                platform,
            ])
            .arg(&work)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let facts: Value = serde_json::from_slice(
            &fs::read(
                coverage_paths::root()
                    .join("coverage")
                    .join(platform)
                    .join("extensions/restructuring/native-plan.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let state = super::measured_state(&facts);
        let archive = |case: &str| read_cfe(&work.join(format!("{case}.cfe")));
        let before = archive("before");
        let profile = match platform {
            "8.3.27.2214" => MssqlNativePlatformProfile::Platform8_3_27_2214,
            "8.5.1.1150" => MssqlNativePlatformProfile::Platform8_5_1_1150,
            _ => unreachable!(),
        };
        let extension_id = decode_base64(facts["extension_id"].as_str().unwrap().as_bytes())
            .try_into()
            .unwrap();
        let mut cases = vec!["report".to_owned(), "control".to_owned()];
        for prefix in ["indexed", "ordered"] {
            for suffix in ["1", "2", "3", "", "5", "6", "7"] {
                cases.push(format!("{prefix}{suffix}"));
            }
        }
        cases.push("indexed-report".to_owned());
        let (mut indexed_plans, mut shape_refusals, mut profile_refusals) = (0, 0, 0);
        for case in cases.iter().map(String::as_str) {
            let after = archive(case);
            let exported = work.join(format!("{case}-export"));
            let outcome = plan_from_source_trees_for_profile(
                &work.join("before-export"),
                &exported,
                before.image(),
                after.image(),
                extension_id,
                &state,
                profile,
            );
            match case {
                "report" => assert!(outcome.unwrap().is_none()),
                "control" => {
                    let plan = outcome.unwrap().expect("new register needs SQL");
                    assert!(
                        plan.touched_tables()
                            .iter()
                            .any(|table| table == "SchemaStorage")
                    );
                }
                indexed
                    if platform == "8.3.27.2214"
                        && indexed.starts_with("indexed")
                        && indexed != "indexed1" =>
                {
                    let ordinal = indexed.strip_prefix("indexed").unwrap();
                    let position = if matches!(ordinal, "" | "-report") {
                        4
                    } else {
                        ordinal.parse::<usize>().unwrap()
                    };
                    let plan = outcome.unwrap().expect("indexed register needs SQL");
                    let names =
                        ibcmd_restructure::names::DbNames::parse_row(&plan.after_names).unwrap();
                    let schema =
                        ibcmd_restructure::schema::DbSchema::parse(&plan.after_schema).unwrap();
                    let before = ibcmd_restructure::names::DbNames::parse_row(&decode_base64(
                        facts["target_names_before"].as_str().unwrap().as_bytes(),
                    ))
                    .unwrap();
                    let added: Vec<_> = names
                        .entries
                        .iter()
                        .filter(|e| !before.entries.contains(e))
                        .collect();
                    let table = added.iter().find(|e| e.kind == "InfoRg").unwrap();
                    let by_dims: Vec<_> = added.iter().filter(|e| e.kind == "ByDims").collect();
                    assert_eq!(by_dims.len(), 1);
                    // Derive the primary key from the source. A shared permutation in
                    // both SQL indexes must not pass by agreeing with itself.
                    let xml = parse_element_tree(
                        &fs::read(exported.join("InformationRegisters/Cov_Delivery.xml")).unwrap(),
                    )
                    .unwrap();
                    let register = xml.child("InformationRegister").unwrap();
                    assert_eq!(register.attr("uuid"), Some(table.uuid.as_str()));
                    let dimensions: Vec<_> = register
                        .child("ChildObjects")
                        .unwrap()
                        .children
                        .iter()
                        .filter(|field| field.name == "Dimension")
                        .map(|field| field.attr("uuid").unwrap())
                        .collect();
                    assert_eq!(dimensions.len(), 7);
                    assert_eq!(by_dims[0].uuid, dimensions[position - 1]);
                    let primary: Vec<_> = dimensions
                        .iter()
                        .map(|id| format!("Fld{}", names.number_of(id, "Fld").unwrap()))
                        .collect();
                    let logical = format!("InfoRg{}", table.number);
                    let indexes = schema.named(&logical).unwrap().indexes().unwrap();
                    assert_eq!(indexes.len(), 2);
                    assert!(indexes[0].unique && indexes[0].clustered);
                    assert_eq!(indexes[0].name, "ByDims");
                    assert_eq!(indexes[0].fields, primary);
                    assert!(indexes[1].unique && !indexes[1].clustered);
                    assert_eq!(indexes[1].name, format!("ByDims{}", by_dims[0].number));
                    let mut secondary = primary.clone();
                    secondary[..position].rotate_right(1);
                    assert_eq!(indexes[1].fields, secondary);
                    for (kind, fields) in [("UNIQUE CLUSTERED", &primary), ("UNIQUE", &secondary)] {
                        let columns = fields
                            .iter()
                            .map(|f| format!("_{f}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let key = format!(" ON dbo._{logical}X1 ({columns})");
                        let ddl = format!("CREATE {kind} INDEX ");
                        assert!(
                            plan.phase_sql()
                                .lines()
                                .any(|line| line.contains(&ddl) && line.contains(&key)),
                            "{platform}/{case}: missing {ddl}{key}"
                        );
                    }
                    let repeat = plan_from_source_trees_for_profile(
                        &exported,
                        &exported,
                        after.image(),
                        after.image(),
                        extension_id,
                        &state,
                        profile,
                    )
                    .unwrap();
                    assert!(repeat.is_none(), "{platform}/{case}: unexpected repeat DDL");
                    indexed_plans += 1;
                }
                _ => {
                    let error = outcome.unwrap_err();
                    let reason = if case == "indexed1" || case.starts_with("ordered") {
                        shape_refusals += 1;
                        "InformationRegister.Cov_Delivery has unmeasured field indexing"
                    } else {
                        profile_refusals += 1;
                        "InformationRegister.Cov_Delivery has unmeasured field indexing for this platform or update"
                    };
                    assert_eq!(error.root_cause().to_string(), reason, "{platform}/{case}");
                    eprintln!("{platform}/{case}: CFE OK, SQL plan refused: {reason}");
                }
            }
        }
        let expected = if platform == "8.3.27.2214" {
            (7, 8, 0)
        } else {
            (0, 8, 7)
        };
        assert_eq!(
            (indexed_plans, shape_refusals, profile_refusals),
            expected,
            "{platform}"
        );
    }
}

// The command API records the export platform process-wide. Keep these
// selections out of the other coverage tests, even when they run in parallel.
#[test]
fn job_and_dialog_updates_match_native_cfe_trees() {
    const CHILD: &str = "IBCMD_TEST_NATIVE_CFE_CYCLES";
    const DONE: &str = "verified job and dialog cycles";
    if std::env::var_os(CHILD).is_none() {
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "extension_transitions::job_and_dialog_updates_match_native_cfe_trees",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success() && stdout.contains(DONE),
            "{stdout}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }
    // Each native variant has its own file count. A removal must also
    // discard the files that only existed in the larger tree.
    let baseline = ("CovRestructureBaseline", 15);
    let update = ("CovRestructureUpdate", 33);
    let two_jobs = ("CovRestructureTwoJobs", 34);
    let plain_jobs = ("CovRestructureTwoPlainJobs", 34);
    let dialog = ("CovRestructureDialogBaseline", 21);
    let import_dialog = ("CovRestructureDialogUpdate", 26);
    let defaults = ("CovRestructureDialogDefaults", 26);
    for build in ["8.3.27.2214", "8.5.1.1150"] {
        check_cfe_cycle(build, baseline, update);
        check_cfe_cycle(build, update, plain_jobs);
        // Change only the second job's Predefined flag and the version.
        check_cfe_cycle(build, two_jobs, plain_jobs);
        check_cfe_cycle(build, baseline, dialog);
        // Add a root module and a form under the existing data processor.
        check_cfe_cycle(build, dialog, import_dialog);
        // Move Confirm into a group and add a command bar button.
        check_cfe_cycle(build, import_dialog, defaults);
    }
    println!("{DONE}");
}

fn check_cfe_cycle(build: &str, a: (&str, usize), b: (&str, usize)) {
    use super::{Verdict, compare_complete_tree, copy_tree, coverage_root, read_tree, sha256_hex};
    use ibcmd_rs::cli::{CfArgs, CfBootstrapArgs, CfCommands, CfCompression, CfExportArgs};
    use ibcmd_rs::commands::cf::run;

    let set = coverage_root().join(build).join("extensions/restructuring");
    let platform = ibcmd_rs::platform::parse(build).unwrap();
    let manifest: Value =
        serde_json::from_slice(&fs::read(set.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["evidence"]["platform_version"], build);
    let temp = TempDirectory::new();
    let base = temp.0.join("base");
    copy_tree(&set.join("input/base"), &base);
    let archive = |id: &str| temp.0.join(format!("{id}.cfe"));
    // Return to A from both the rebuilt B and the platform's original B.
    for (id, (target, expected_files), previous) in [
        ("a", a, None),
        ("b", b, None),
        ("forward", b, Some("a")),
        ("reverse", a, Some("forward")),
        ("independent", a, Some("b")),
    ] {
        let context = format!("{build}/{target}/{id}");
        let source = set.join("native").join(target);
        let expected = read_tree(&source);
        assert_eq!(expected.len(), expected_files, "{context}");
        let file = archive(id);
        if let Some(previous) = previous {
            let input = temp.0.join(format!("{id}-source"));
            copy_tree(&source, &input);
            run(CfArgs {
                command: CfCommands::Bootstrap(CfBootstrapArgs {
                    source_dir: input,
                    output: file.clone(),
                    source_limits: Default::default(),
                    platform: Some(platform),
                    source_version: platform.xml_version(),
                    base_source: Some(base.clone()),
                    extension_source: None,
                    source_cfe: Some(archive(previous)),
                    target_profile: String::new(),
                    profile_dir: None,
                    revision: None,
                    storage_version: 5,
                    page_size: None,
                    reserved: 0,
                    base_free: false,
                }),
            })
            .unwrap_or_else(|e| panic!("{context} bootstrap: {e}"));
        } else {
            let variant = manifest["variants"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["name"] == target)
                .unwrap_or_else(|| panic!("{context} missing variant"));
            assert_eq!(variant["status"], "platform_proven", "{context}");
            let input = &variant["file"];
            let path = set.join(input["path"].as_str().unwrap());
            let bytes = decode_base64(&fs::read(path).unwrap());
            assert_eq!(
                sha256_hex(&bytes),
                input["decoded_sha256"].as_str().unwrap(),
                "{context}"
            );
            fs::write(&file, bytes).unwrap();
        }
        assert_eq!(
            default_roles_state(&file, &expected["Configuration.xml"], &context),
            Some(3),
            "{context} DefaultRoles"
        );
        let output = temp.0.join(id);
        run(CfArgs {
            command: CfCommands::Export(CfExportArgs {
                input: file,
                output_dir: output.clone(),
                profile: "storage:cf-cli".into(),
                compression: CfCompression::RawDeflate,
                platform: Some(platform),
                source_version: platform.xml_version(),
                base_source: Some(base.clone()),
                overwrite: false,
                index: false,
                fail_on_opaque: true,
                update: false,
            }),
        })
        .unwrap_or_else(|e| panic!("{context} export: {e}"));
        assert_eq!(
            compare_complete_tree(&expected, &read_tree(&output)),
            Verdict::Equal,
            "{context}"
        );
    }
    assert_eq!(
        compare_complete_tree(&read_tree(&set.join("input/base")), &read_tree(&base)),
        Verdict::Equal,
        "{build}/{} base",
        a.0
    );
}

// The native and rebuilt CFE can export identical XML even if DefaultRoles
// has changed from Extended (3) to Recorded (2). Inspect the stored header.
pub(super) fn default_roles_state(path: &Path, xml: &[u8], context: &str) -> Option<u8> {
    use ibcmd_format_schema::extension_properties::guid_for;
    use ibcmd_rs::extension::adoption;
    use ibcmd_rs::metadata_model::root::MODULE_GROUP_CLASS_ID;

    let doc = parse_element_tree(xml).unwrap();
    let cfg = doc.child("Configuration").unwrap();
    let module = cfg
        .child("InternalInfo")
        .unwrap()
        .children_named("ContainedObject")
        .find(|e| e.child_text("ClassId") == Some(MODULE_GROUP_CLASS_ID))
        .and_then(|e| e.child_text("ObjectId"))
        .unwrap_or_else(|| panic!("{context} missing module group"));

    // The row is keyed by the configuration, its header by the module group.
    let archive = read_cfe(path);
    let row = archive
        .entry(cfg.attr("uuid").unwrap())
        .unwrap_or_else(|| panic!("{context} missing configuration row"));
    let text = std::str::from_utf8(row.unpacked_payload()).unwrap();
    let header = adoption::header_of(text, module)
        .and_then(adoption::parse)
        .unwrap_or_else(|| panic!("{context} missing configuration header"));
    assert!(header.adopted, "{context}");
    let roles = guid_for("Configuration", "DefaultRoles").unwrap();
    header.state(roles)
}
