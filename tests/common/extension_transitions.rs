use super::{coverage_paths, decode_base64};
use crate::coverage_compare::TempDirectory;
use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance};
use ibcmd_rs::mssql_extension_restructure::plan_from_source_trees;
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
        for case in cases.iter().map(String::as_str) {
            let after = archive(case);
            let outcome = plan_from_source_trees(
                &work.join("before-export"),
                &work.join(format!("{case}-export")),
                before.image(),
                after.image(),
                decode_base64(facts["extension_id"].as_str().unwrap().as_bytes())
                    .try_into()
                    .unwrap(),
                &state,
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
