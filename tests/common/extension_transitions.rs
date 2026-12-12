use super::{coverage_paths, decode_base64};
use crate::coverage_compare::TempDirectory;
use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance};
use ibcmd_rs::mssql_extension_restructure::plan_from_source_trees_for_profile;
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
        let mut cases = vec!["report".to_owned(), "control".to_owned()];
        for prefix in ["indexed", "ordered"] {
            for suffix in ["1", "2", "3", "", "5", "6", "7"] {
                cases.push(format!("{prefix}{suffix}"));
            }
        }
        cases.push("indexed-report".to_owned());
        for case in cases.iter().map(String::as_str) {
            let after = archive(case);
            let outcome = plan_from_source_trees_for_profile(
                &work.join("before-export"),
                &work.join(format!("{case}-export")),
                before.image(),
                after.image(),
                decode_base64(facts["extension_id"].as_str().unwrap().as_bytes())
                    .try_into()
                    .unwrap(),
                &state,
                match platform {
                    "8.3.27.2214" => ibcmd_rs::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_3_27_2214,
                    "8.5.1.1150" => ibcmd_rs::mssql_platform_profile::MssqlNativePlatformProfile::Platform8_5_1_1150,
                    _ => unreachable!(),
                },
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
                    let number = names.number_of(&by_dims[0].uuid, "Fld").unwrap();
                    let logical = format!("InfoRg{}", table.number);
                    let indexes = schema.named(&logical).unwrap().indexes().unwrap();
                    assert_eq!(indexes.len(), 2);
                    assert!(indexes[0].unique && indexes[0].clustered);
                    assert_eq!(indexes[0].name, "ByDims");
                    assert_eq!(indexes[0].fields.len(), 7);
                    assert_eq!(indexes[0].fields[position - 1], format!("Fld{number}"));
                    assert!(indexes[1].unique && !indexes[1].clustered);
                    assert_eq!(indexes[1].name, format!("ByDims{}", by_dims[0].number));
                    let mut expected = indexes[0].fields.clone();
                    expected[..position].rotate_right(1);
                    assert_eq!(indexes[1].fields, expected);
                    let columns = expected
                        .iter()
                        .map(|f| format!("_{f}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let key = format!(" ON dbo._{logical}X1 ({columns})");
                    assert!(plan.phase_sql().lines().any(|line| line.contains("CREATE UNIQUE INDEX") && line.contains(&key)), "missing secondary SQL key for {case}");
                }
                _ => {
                    let error = format!("{:#}", outcome.unwrap_err());
                    assert!(
                        error.contains(
                            "InformationRegister.Cov_Delivery has unmeasured field indexing"
                        ),
                        "{platform}/{case}: {error}"
                    );
                    eprintln!("{platform}/{case} #1067: SQL publication remains unmeasured");
                }
            }
        }
    }
}
