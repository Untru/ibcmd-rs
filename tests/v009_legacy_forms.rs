//! End-to-end integration tests for legacy managed-form upgrade fixes:
//! - #1282: Non-empty `{5004, N, ...}` choice parameter links in legacy InputField options
//! - #1284: Container `2` with root `36` or `38`, plus `(container, root)` diagnostics
//! - #1287: Root-46 Form Attributes conditional-appearance binding chain consistency

use crate::common;

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use ibcmd_cf::payload::{PayloadEncoding, decode_payload, encode_payload};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_v8::{
    reader::StreamingReader,
    writer::{Format15Document, Format15Element, write_format15_to_vec},
};

const PROBE_FORM_ENTRY: &str = "678942a1-15e4-4678-b709-dbcbb2f93540.0";
const PROBE_FORM_XML: &str =
    "ChartsOfCharacteristicTypes/FixtureTypes/Forms/ProbeForm/Ext/Form.xml";

fn fixture(suite: &str, file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/v009_legacy_forms")
        .join(suite)
        .join(file)
}

fn export_cf(input: &Path, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(input)
        .arg(out)
        .args([
            "--platform",
            "8.3.27",
            "--no-prompt",
            "--report-endpoint",
            "off",
        ])
        .output()
        .expect("run ibcmd-rs cf export")
}

fn patch_probe_form_cf(source: &Path, mut mutate: impl FnMut(String) -> String) -> Vec<u8> {
    let bytes = fs::read(source).expect("read fixture cf");
    let mut reader = StreamingReader::open_default(Cursor::new(bytes)).expect("open cf reader");
    let names: Vec<String> = reader
        .index()
        .entries
        .iter()
        .map(|entry| entry.name.clone())
        .collect();
    let mut elements = Vec::with_capacity(names.len());
    let mut patched = false;
    for (index, name) in names.into_iter().enumerate() {
        let data = reader.read_entry_data(index).expect("read cf entry");
        let data = if name == PROBE_FORM_ENTRY {
            let raw = data.expect("probe form entry has payload");
            let decoded =
                decode_payload(PayloadEncoding::RawDeflate, &raw, ResourceLimits::default())
                    .expect("inflate probe form");
            let text = std::str::from_utf8(decoded.bytes())
                .expect("probe form is UTF-8")
                .to_owned();
            let updated = mutate(text);
            patched = true;
            Some(
                encode_payload(
                    PayloadEncoding::RawDeflate,
                    updated.as_bytes(),
                    ResourceLimits::default(),
                )
                .expect("deflate patched probe form"),
            )
        } else {
            data
        };
        elements.push(Format15Element::named(&name, data));
    }
    assert!(patched, "probe form entry {PROBE_FORM_ENTRY} not found");
    write_format15_to_vec(&Format15Document::new(7, elements)).expect("write patched cf")
}

#[test]
fn issue_1282_legacy_choice_parameter_links_match_modern_export() {
    let modern_out = common::temp_dir("v009-1282-modern");
    let modern_run = export_cf(&fixture("issue_1282", "modern.cf"), &modern_out);
    assert!(
        modern_run.status.success(),
        "modern.cf failed: {}",
        String::from_utf8_lossy(&modern_run.stderr)
    );
    let modern_xml = fs::read_to_string(modern_out.join(PROBE_FORM_XML)).expect("modern Form.xml");
    assert!(modern_xml.contains("<ChoiceParameterLinks>"));
    assert!(modern_xml.contains("<xr:Name>Filter.Owner</xr:Name>"));
    assert!(modern_xml.contains("<xr:DataPath xsi:type=\"xs:string\">1</xr:DataPath>"));
    assert!(modern_xml.contains("<xr:ValueChange>Clear</xr:ValueChange>"));

    let empty_out = common::temp_dir("v009-1282-empty");
    let empty_run = export_cf(&fixture("issue_1282", "empty.cf"), &empty_out);
    assert!(
        empty_run.status.success(),
        "empty.cf failed: {}",
        String::from_utf8_lossy(&empty_run.stderr)
    );
    let empty_xml = fs::read_to_string(empty_out.join(PROBE_FORM_XML)).expect("empty Form.xml");
    assert!(!empty_xml.contains("<ChoiceParameterLinks>"));

    for case in ["root37.cf", "root42.cf", "root46.cf"] {
        let out = common::temp_dir(&format!("v009-1282-{case}"));
        let run = export_cf(&fixture("issue_1282", case), &out);
        assert!(
            run.status.success(),
            "{case} failed: {}\n{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let actual_xml = fs::read_to_string(out.join(PROBE_FORM_XML)).expect("exported Form.xml");
        assert_eq!(
            actual_xml, modern_xml,
            "{case} Form.xml drifted from modern.cf"
        );
    }
}

#[test]
fn issue_1282_contradictory_stored_choice_parameter_links_fail_closed() {
    let cases = [
        (
            "mismatched-5006-5007",
            r#"{5007,1,"Filter.Owner",1,{1},0,"",""}"#,
            r#"{5007,1,"Filter.Other",1,{1},0,"",""}"#,
        ),
        (
            "stored-5004-with-5007",
            r#"{5006,1,"Filter.Owner",1,{1},0}"#,
            r#"{5004,1,"Filter.Owner",1,{1},0}"#,
        ),
    ];

    for (label, needle, replacement) in cases {
        let patched_cf = common::temp_file(&format!("v009-1282-neg-{label}"), "cf");
        let bytes = patch_probe_form_cf(&fixture("issue_1282", "modern.cf"), |body| {
            assert!(body.contains(needle), "{label}: missing needle {needle}");
            body.replacen(needle, replacement, 1)
        });
        fs::write(&*patched_cf, bytes).expect("write negative cf");

        let out = common::temp_dir(&format!("v009-1282-neg-out-{label}"));
        let run = export_cf(&patched_cf, &out);
        assert!(
            !run.status.success(),
            "{label}: contradictory pair unexpectedly succeeded"
        );
        assert!(
            !out.join(PROBE_FORM_XML).exists(),
            "{label}: contradictory pair must not emit Form.xml"
        );
    }
}

#[test]
fn issue_1284_container_2_roots_36_and_38_export_like_control() {
    let control_out = common::temp_dir("v009-1284-control");
    let control_run = export_cf(&fixture("issue_1284", "control.cf"), &control_out);
    assert!(
        control_run.status.success(),
        "control.cf failed: {}",
        String::from_utf8_lossy(&control_run.stderr)
    );
    let control_xml =
        fs::read_to_string(control_out.join(PROBE_FORM_XML)).expect("control Form.xml");

    for case in ["root36.cf", "root38.cf"] {
        let out = common::temp_dir(&format!("v009-1284-{case}"));
        let run = export_cf(&fixture("issue_1284", case), &out);
        assert!(
            run.status.success(),
            "{case} failed: {}\n{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let actual_xml = fs::read_to_string(out.join(PROBE_FORM_XML)).expect("exported Form.xml");
        assert_eq!(
            actual_xml, control_xml,
            "{case} Form.xml drifted from control.cf"
        );
    }
}

#[test]
fn issue_1284_unsupported_container_root_pair_reports_both_revisions() {
    let patched_cf = common::temp_file("v009-1284-neg-2-35", "cf");
    let bytes = patch_probe_form_cf(&fixture("issue_1284", "control.cf"), |body| {
        assert!(
            body.contains("{2,{37,"),
            "missing expected container/root prefix"
        );
        body.replacen("{2,{37,", "{2,{35,", 1)
    });
    fs::write(&*patched_cf, bytes).expect("write negative cf");

    let out = common::temp_dir("v009-1284-neg-out-2-35");
    let run = export_cf(&patched_cf, &out);
    assert!(
        !run.status.success(),
        "unsupported (2, 35) unexpectedly succeeded"
    );
    assert!(
        !out.join(PROBE_FORM_XML).exists(),
        "unsupported (2, 35) must not emit Form.xml"
    );
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        combined.contains("container revision 2") && combined.contains("root revision 35"),
        "expected both container and root revision in error, got:\n{combined}"
    );
}

#[test]
fn issue_1287_root_46_conditional_appearance_bindings_export_consistently() {
    let mut exported = Vec::new();
    for (case, expected_attr_id) in [
        ("control4.cf", "4"),
        ("binding1.cf", "1"),
        ("binding3.cf", "3"),
    ] {
        let out = common::temp_dir(&format!("v009-1287-{case}"));
        let run = export_cf(&fixture("issue_1287", case), &out);
        assert!(
            run.status.success(),
            "{case} failed: {}\n{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let xml = fs::read_to_string(out.join(PROBE_FORM_XML)).expect("exported Form.xml");
        assert!(
            xml.contains(&format!(
                r#"<Attribute name="Object" id="{expected_attr_id}">"#
            )),
            "{case}: missing attribute id {expected_attr_id}"
        );
        let ca_start = xml
            .find("<ConditionalAppearance>")
            .expect("ConditionalAppearance block present");
        let ca_end = xml
            .find("</ConditionalAppearance>")
            .expect("ConditionalAppearance closing tag present");
        let ca_block = &xml[ca_start..ca_end + "</ConditionalAppearance>".len()];
        assert!(ca_block.contains("<dcsset:field>Probe</dcsset:field>"));
        assert!(
            ca_block.contains("<dcsset:left xsi:type=\"dcscor:Field\">Object.Вид</dcsset:left>")
        );
        assert!(ca_block.contains("<dcsset:comparisonType>Filled</dcsset:comparisonType>"));
        assert!(ca_block.contains("<dcscor:value xsi:type=\"xs:string\">Example</dcscor:value>"));
        exported.push((case, ca_block.to_owned()));
    }
    assert_eq!(
        exported[1].1, exported[0].1,
        "binding1 ConditionalAppearance drifted"
    );
    assert_eq!(
        exported[2].1, exported[0].1,
        "binding3 ConditionalAppearance drifted"
    );
}

#[test]
fn issue_1287_mismatched_conditional_appearance_chains_fail_closed() {
    let patched_cf = common::temp_file("v009-1287-neg-mismatch", "cf");
    let bytes = patch_probe_form_cf(&fixture("issue_1287", "binding1.cf"), |body| {
        let needle = r#"{2,{1},{-10}},{1,{1}}"#;
        assert!(body.contains(needle), "missing expected binding chains");
        // Use `{2,{2},{-10}}` with `{1,{1}}` so any accidental 2->1 swap would have masked it.
        body.replacen(needle, r#"{2,{2},{-10}},{1,{1}}"#, 1)
    });
    fs::write(&*patched_cf, bytes).expect("write negative cf");

    let out = common::temp_dir("v009-1287-neg-out-mismatch");
    let run = export_cf(&patched_cf, &out);
    assert!(
        !run.status.success(),
        "mismatched owner_chain/resolved_chain unexpectedly succeeded"
    );
    assert!(
        !out.join(PROBE_FORM_XML).exists(),
        "mismatched chains must not emit Form.xml"
    );
}
