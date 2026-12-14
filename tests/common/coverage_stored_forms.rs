//! The storage layout may differ from the target XML dialect. Both the
//! retained storage and the exported tree must match their respective inputs.
use super::{TempDirectory, coverage_root, decode_base64, ibcmd_rs, read_tree};
use ibcmd_filedb::FileDb;
use std::{collections::BTreeMap, fs};

fn payloads(db: &mut FileDb, table: &str) -> BTreeMap<(String, u32), Vec<u8>> {
    let mut result = BTreeMap::new();
    for row in db.config_rows(table).unwrap() {
        if table == "CONFIGSAVE" && row.file_name.eq_ignore_ascii_case("deleted") {
            continue;
        }
        let key = (row.file_name, row.part_no);
        assert!(
            result.insert(key, row.binary).is_none(),
            "duplicate {table} row"
        );
    }
    assert!(!result.is_empty(), "empty {table}");
    result
}

#[test]
fn older_profile_keeps_the_original_common_form_storage() {
    check_common_forms(
        "8.3.27.2214",
        &[
            "corpus-cross-field-combinations-from85",
            "corpus-cross-forms-from85",
            "corpus-cross-observed-scalars-from85",
            "corpus-release-list-rules-from85",
            "corpus-stored-command-panels",
            "corpus-stored-context-panels",
            "corpus-stored-group-behavior-panels",
            "corpus-stored-scalar-panels",
        ],
    );
}

#[test]
fn historical_common_forms_retain_the_original_storage() {
    for platform in ["8.3.27.2214", "8.5.1.1150"] {
        check_common_forms(
            platform,
            &[
                "corpus-legacy-dynamic-table42",
                "corpus-legacy-html-layout37",
            ],
        );
    }
}

fn check_common_forms(platform: &str, fixtures: &[&str]) {
    let mut failures = Vec::new();
    for &fixture in fixtures {
        let set = coverage_root().join(platform).join(fixture);
        let temp = TempDirectory::new();
        let input = temp.0.join("stored.cf");
        let out = temp.0.join("dump");
        let database = temp.0.join("db");
        let db = format!("--db-path={}", database.display());
        let recovery = format!("--data={}", temp.0.join("recovery").display());
        fs::write(
            &input,
            decode_base64(&fs::read(set.join("configuration.cf.b64")).unwrap()),
        )
        .unwrap();
        let run = |op: &[&std::ffi::OsStr]| {
            let mut args = op.to_vec();
            args.extend(
                [db.as_str(), "--platform", platform, "--no-prompt"].map(std::ffi::OsStr::new),
            );
            ibcmd_rs(&args)
        };
        for args in [
            ["infobase", "create", "--create-database", "--locale=ru_RU"],
            ["infobase", "config", "load", input.to_str().unwrap()],
        ] {
            let result = run(&args.map(AsRef::as_ref));
            assert!(result.status.success(), "{fixture}: {result:?}");
        }
        let staged = payloads(&mut FileDb::open(&database).unwrap(), "CONFIGSAVE");
        let apply = run(&[
            "infobase".as_ref(),
            "config".as_ref(),
            "apply".as_ref(),
            recovery.as_ref(),
        ]);
        if !apply.status.success() {
            failures.push(format!("{platform}/{fixture}: {apply:?}"));
            continue;
        }
        {
            let mut active = FileDb::open(&database).unwrap();
            assert!(
                active.config_rows("CONFIGSAVE").unwrap().is_empty(),
                "{fixture}"
            );
            let stored = payloads(&mut active, "CONFIG");
            assert_eq!(stored.len(), staged.len(), "{fixture}");
            for (key, bytes) in staged {
                assert!(
                    stored.get(&key) == Some(&bytes),
                    "{fixture} changed {key:?}"
                );
            }
        }
        let export = run(&[
            "infobase".as_ref(),
            "config".as_ref(),
            "export".as_ref(),
            out.as_os_str(),
        ]);
        assert!(export.status.success(), "{fixture}: {export:?}");
        let expected = read_tree(&set.join("native"));
        assert!(expected.contains_key("Configuration.xml"), "{fixture}");
        assert!(
            expected.keys().any(|path| path.starts_with("CommonForms/")),
            "{fixture}"
        );
        let actual = read_tree(&out);
        assert_eq!(
            actual.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>(),
            "{fixture}"
        );
        for (path, bytes) in expected {
            assert!(actual[&path] == bytes, "{fixture}/{path}");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
