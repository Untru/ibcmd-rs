use super::{coverage_paths, decode_base64};
use crate::coverage_compare::TempDirectory;
use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance};
use ibcmd_rs::metadata_model::xml::parse_element_tree;
use ibcmd_rs::mssql_extension_restructure::plan_from_source_trees_for_profile;
use ibcmd_rs::mssql_platform_profile::MssqlNativePlatformProfile;
use serde_json::Value;
use std::{fs, process::Command};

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
        let archive = |case: &str| {
            let packed = fs::read(work.join(format!("{case}.cfe"))).unwrap();
            decode_archive_uniform(
                std::io::Cursor::new(&packed),
                ResourceLimits::for_input_bytes(packed.len() as u64),
                StorageProfileId::parse("mssql-extension-8.3.27").unwrap(),
                StorageProvenance::new("generated versioned CFE").unwrap(),
                PayloadEncoding::RawDeflate,
            )
            .unwrap()
        };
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
