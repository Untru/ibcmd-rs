//! A configuration role's rights. The fixtures are the clean-room configuration
//! with one role, built and dumped by 8.3.27.2214
//! (`_onecdec/make_role_rights_fixtures.py`).

use crate::common;

use std::fs;

fn rights_case(case: &str) {
    let dir = common::fixture("role_rights").join(case);
    let out = common::temp_dir(&format!("role-rights-{case}"));
    let run = common::export(&dir.join("input.cf"), &out);
    assert!(
        run.status.success(),
        "{case}: {}",
        String::from_utf8_lossy(&run.stdout)
    );
    let expected = fs::read(dir.join("Rights.xml")).unwrap();
    let actual = fs::read(out.join("Roles/РольПроверка/Ext/Rights.xml")).unwrap_or_default();
    assert!(
        expected == actual,
        "{case}\n--- native\n{}\n--- ours\n{}",
        String::from_utf8_lossy(&expected),
        String::from_utf8_lossy(&actual)
    );
}

#[test]
fn exclusive_mode_termination_diverging_from_the_new_objects_flag_is_printed() {
    // Both directions: the flag false and the right true (ИТК), the flag true
    // and the right false -- the second was printed on inference only.
    rights_case("new_false_emt_true");
    rights_case("new_true_emt_false");
}

#[test]
fn configuration_rights_markers_9_and_10_export_the_same_native_file() {
    use ibcmd_cf::{
        archive::decode_packed_archive,
        preamble::{PreambleMode, write_format16_archive_to_vec},
    };
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_v8::writer::{Format16Document, Format16Element, Format16Payload};

    // #1417: 8.3.27.2342 produced the same 582 bytes for both markers.
    const KEY: &str = "6a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d.0";
    const PATH: &str = "Roles/РольПроверка/Ext/Rights.xml";
    let donor = common::fixture("role_rights/new_false_emt_true");
    let expected = fs::read(donor.join("Rights.xml")).unwrap();
    assert_eq!(expected.len(), 582);
    let archive = decode_packed_archive(
        fs::File::open(donor.join("input.cf")).unwrap(),
        ResourceLimits::default(),
        StorageProfileId::parse("storage:role-markers").unwrap(),
    )
    .unwrap();
    let (meta, _, entries) = archive.into_parts();
    let rights = entries.iter().find(|e| e.name() == KEY).unwrap();
    let raw = ibcmd_module_blob::inflate_raw(rights.payload()).unwrap();
    let tail = raw.strip_prefix(b"\xef\xbb\xbf{10,").unwrap();
    for marker in [10, 9] {
        let root = common::Scratch::new("role-markers");
        let input = root.join("case.cf");
        let output = root.join("xml");
        let mut plain = format!("\u{feff}{{{marker},").into_bytes();
        plain.extend_from_slice(tail);
        let packed = ibcmd_module_blob::deflate_raw(&plain).unwrap();
        let elements = entries
            .iter()
            .map(|entry| {
                let payload = if entry.name() == KEY {
                    &packed
                } else {
                    entry.payload()
                };
                Format16Element::named(entry.name(), Some(Format16Payload::from_bytes(payload)))
            })
            .collect();
        let cf = write_format16_archive_to_vec(
            &PreambleMode::preserve(meta.raw_preamble().to_vec()).unwrap(),
            &mut Format16Document::new(meta.storage_version(), elements),
        )
        .unwrap();
        fs::write(&input, cf).unwrap();
        let run = std::process::Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["--telemetry", "cf", "export"])
            .arg(input)
            .arg(&output)
            .args(["--platform", "8.3.27", "--no-prompt"])
            .output()
            .unwrap();
        assert!(run.status.success(), "marker {marker}: {run:?}");
        let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
        let record = report["export"]["storage"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["logical_name"] == KEY)
            .unwrap();
        assert_eq!(
            record["disposition"], "supported",
            "marker {marker}: {record}"
        );
        assert_eq!(record["outputs"], serde_json::json!([PATH]));
        assert_eq!(
            fs::read(output.join(PATH)).unwrap(),
            expected,
            "marker {marker}"
        );
    }
}
