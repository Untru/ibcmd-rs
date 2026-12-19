//! Ext/HomePageWorkArea.xml read from the configuration's home page blob. The
//! fixtures are the clean-room configuration with two common forms on its home
//! page, built and dumped by 8.3.27.2214 (`one_column_v85` saved by
//! 8.5.1.1529), `_onecdec/make_home_page_fixtures.py`.

use crate::common;

use std::{fs, process::Command};

fn home_page_case(case: &str, source_version: &str) {
    let dir = common::fixture("home_page").join(case);
    let out = common::temp_dir(&format!("home-page-{case}"));
    let run = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(dir.join("input.cf"))
        .arg(&*out)
        .args(["--source-version", source_version, "--overwrite"])
        .output()
        .expect("run ibcmd-rs");
    assert!(
        run.status.success(),
        "{case}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    // `one_column_v85/input.cf` was saved by 8.5.1.1529 and exports cleanly in
    // XML 2.21, while the reference HomePageWorkArea.xml was dumped by 8.3.27
    // in 2.20; 2.21 differs in the version attribute alone (see cf_platform_8_5.rs).
    let expected = if source_version == "2.20" {
        fs::read(dir.join("HomePageWorkArea.xml")).unwrap()
    } else {
        fs::read_to_string(dir.join("HomePageWorkArea.xml"))
            .unwrap()
            .replace("version=\"2.20\"", &format!("version=\"{source_version}\""))
            .into_bytes()
    };
    let actual = fs::read(out.join("Ext/HomePageWorkArea.xml")).unwrap_or_default();
    assert!(
        expected == actual,
        "{case}\n--- native\n{}\n--- ours\n{}",
        String::from_utf8_lossy(&expected),
        String::from_utf8_lossy(&actual)
    );
}

#[test]
fn every_work_area_template_is_named() {
    // The blob stores the template as 0 OneColumn, 1 TwoColumnsEqualWidth,
    // 2 TwoColumnsVariableWidth; a one-column page prints its items under
    // `<Column>`.
    home_page_case("one_column", "2.20");
    home_page_case("two_equal", "2.20");
    home_page_case("two_variable", "2.20");
    home_page_case("one_column_v85", "2.21");
}

#[test]
fn mobile_command_interface_placement_follows_the_columns() {
    // The field after the columns: 0 Top, 1 Bottom, 2 None (not printed). An
    // empty column is `<RightColumn/>`.
    home_page_case("one_column_top", "2.20");
    home_page_case("two_equal_bottom", "2.20");
}
