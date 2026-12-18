//! End-to-end and byte-for-byte parity tests for MOXCEL legacy drawings and charts
//! (issues #1283 and #1285), verified against native 8.3.27.2214 `ibcmd config export`.

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn moxel_legacy_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/v009-moxel-legacy")
        .join(name)
}

fn export_cf(input: &Path, out: &Path) -> std::process::Output {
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

/// Issue #1283: MOXCEL kind-4 `Object` drawings (`621e95f1-064f-11d4-9400-008048da11f9`)
/// export cleanly for both observed CLSIDs (`DrawingA` and `DrawingB`) with
/// `<drawingType>Object</drawingType>`, coordinates, `autoSize`, `pictureSize`
/// `Stretch`, and `zOrder`, matching native 8.3.27.2214.
#[test]
fn kind4_object_drawings_export_cleanly_in_cf() {
    let out = common::temp_dir("v009-moxel-kind4-drawings");
    let run = export_cf(&moxel_legacy_fixture("drawings.cf"), &out);
    assert!(
        run.status.success(),
        "drawings.cf export failed: stdout={} stderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );

    let control = fs::read_to_string(out.join("CommonTemplates/Control/Ext/Template.xml"))
        .expect("Control Template.xml");
    assert!(control.contains("<drawingType>Rectangle</drawingType>"));

    for name in ["DrawingA", "DrawingB"] {
        let xml = fs::read_to_string(out.join(format!("CommonTemplates/{name}/Ext/Template.xml")))
            .unwrap_or_else(|err| panic!("missing {name} Template.xml: {err}"));
        assert!(
            xml.contains(
                "\t<drawing>\r\n\
                 \t\t<drawingType>Object</drawingType>\r\n\
                 \t\t<id>1</id>\r\n\
                 \t\t<formatIndex>1</formatIndex>\r\n\
                 \t\t<beginRow>0</beginRow>\r\n\
                 \t\t<beginRowOffset>0</beginRowOffset>\r\n\
                 \t\t<endRow>1</endRow>\r\n\
                 \t\t<endRowOffset>0</endRowOffset>\r\n\
                 \t\t<beginColumn>0</beginColumn>\r\n\
                 \t\t<beginColumnOffset>0</beginColumnOffset>\r\n\
                 \t\t<endColumn>1</endColumn>\r\n\
                 \t\t<endColumnOffset>0</endColumnOffset>\r\n\
                 \t\t<autoSize>false</autoSize>\r\n\
                 \t\t<pictureSize>Stretch</pictureSize>\r\n\
                 \t\t<zOrder>1</zOrder>\r\n\
                 \t</drawing>\r\n"
            ),
            "{name} Template.xml did not match native 8.3.27.2214 Object drawing block:\n{xml}"
        );
    }
}

fn normalize_crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Issue #1285: Legacy Chart 53, Chart 54, Chart 67 (`id_count = 0`, 198 fields)
/// and GanttChart 17 wrapping Chart 53 render byte-for-byte identical `<object>`
/// XML to native 8.3.27.2214.
#[test]
fn legacy_chart_versions_match_native_8_3_27_byte_for_byte() {
    for case in ["chart-v53", "chart-v54", "chart-v67-id0"] {
        let payload = fs::read_to_string(moxel_legacy_fixture(&format!("{case}-payload.txt")))
            .expect("payload");
        let expected = normalize_crlf(
            &fs::read_to_string(moxel_legacy_fixture(&format!("{case}-native-object.xml")))
                .expect("native object xml"),
        );
        let actual = ibcmd_moxel::parse_and_render_moxel_chart_for_test(&payload)
            .unwrap_or_else(|| panic!("{case} payload failed to decode"));
        assert_eq!(
            actual, expected,
            "{case} rendered XML diverged from native 8.3.27.2214"
        );
    }

    let gantt_payload = fs::read_to_string(moxel_legacy_fixture("gantt-v17-chart-v53-payload.txt"))
        .expect("gantt payload");
    let gantt_expected = normalize_crlf(
        &fs::read_to_string(moxel_legacy_fixture(
            "gantt-v17-chart-v53-native-object.xml",
        ))
        .expect("native gantt xml"),
    );
    let gantt_actual = ibcmd_moxel::parse_and_render_moxel_gantt_chart_for_test(&gantt_payload)
        .expect("gantt-v17-chart-v53 payload failed to decode");
    assert_eq!(
        gantt_actual, gantt_expected,
        "gantt-v17-chart-v53 rendered XML diverged from native 8.3.27.2214"
    );
}

/// Issue #1285: Full `cf export` succeeds on clean-room CF archives carrying
/// native-valid Chart 53 and GanttChart 17 wrapping Chart 53 templates.
#[test]
fn legacy_chart_v53_and_gantt17_cf_export_succeed() {
    for (cf_name, expected_fragment) in [
        ("chart-v53.cf", "xsi:type=\"d3p1:Chart\""),
        ("gantt-v17-chart-v53.cf", "xsi:type=\"d3p1:GanttChart\""),
    ] {
        let out = common::temp_dir(&format!("v009-moxel-{}", cf_name.trim_end_matches(".cf")));
        let run = export_cf(&moxel_legacy_fixture(cf_name), &out);
        assert!(
            run.status.success(),
            "{cf_name} export failed: stdout={} stderr={}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let xml = fs::read_to_string(out.join("CommonTemplates/ChartPolicySeed/Ext/Template.xml"))
            .expect("exported Template.xml");
        assert!(
            xml.contains(expected_fragment),
            "{cf_name}: missing {expected_fragment}"
        );
    }
}

/// Issue #1285 (negative): Zero-filled / corrupt legacy chart records MUST still
/// fail closed (never silently drop drawings) and report the rejected chart /
/// nested Gantt chart versions in the export diagnostics.
#[test]
fn corrupt_zeroed_legacy_charts_fail_closed_with_version_diagnostics() {
    let out = common::temp_dir("v009-moxel-corrupt-charts");
    let run = export_cf(&moxel_legacy_fixture("charts-zeroed-corrupt.cf"), &out);
    assert!(
        !run.status.success(),
        "corrupt zeroed charts.cf must fail closed"
    );
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    for expected in [
        "chart version 53",
        "chart version 54",
        "chart version 67",
        "gantt chart version 17 (chart version 53)",
    ] {
        assert!(
            combined.contains(expected),
            "expected diagnostic `{expected}` in output:\n{combined}"
        );
    }
    assert!(
        out.join("CommonTemplates/Control/Ext/Template.xml")
            .exists(),
        "Control template should still export"
    );
}
