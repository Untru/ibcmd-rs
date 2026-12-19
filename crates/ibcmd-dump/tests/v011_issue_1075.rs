//! Integration regressions for GitHub issue #1075:
//! adopted object property entries in uncontrolled state `0` (`STATE_NOT_CONTROLLED`)
//! across all 21 synthetic pairs (42 CFE files) verified in 1C Configurator 8.3.27.2342,
//! plus fail-closed negative CFE fixtures for unknown GUIDs, unknown states, and
//! unverified controlled states.

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use ibcmd_cf::{archive::decode_packed_archive, export::StorageExportDisposition};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_dump::mssql_dump::{
    StorageImageSourceExportReport, extension::export_extension_entries_to_source,
};
use ibcmd_platform_spec::legacy_version::InfobaseConfigSourceVersion;

static EXTENSION_EXPORT_LOCK: Mutex<()> = Mutex::new(());

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new(label: &str) -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ibcmd-v011-i1075-{label}-{}-{nonce}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/v011_issue_1075")
        .join(rel)
}

fn export_cfe(rel: &str, out: &Path) -> StorageImageSourceExportReport {
    let bytes = fs::read(fixture_path(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
    let archive = decode_packed_archive(
        Cursor::new(bytes),
        ResourceLimits::default(),
        StorageProfileId::parse("cf-format15").unwrap(),
    )
    .unwrap_or_else(|e| panic!("decode archive {rel}: {e}"));
    let (_, source_profile, raw_entries) = archive.into_parts();
    let entries = raw_entries
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect();
    let _guard = EXTENSION_EXPORT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    export_extension_entries_to_source(
        source_profile.as_str(),
        entries,
        out,
        true,
        InfobaseConfigSourceVersion::V2_20,
    )
    .unwrap_or_else(|e| panic!("export CFE {rel}: {e:#}"))
}

fn assert_all_supported(report: &StorageImageSourceExportReport, label: &str) {
    assert_eq!(
        report.storage.failed, 0,
        "{label}: unexpected failed entries: {:?}",
        report.storage.entries
    );
    assert_eq!(
        report.storage.opaque, 0,
        "{label}: unexpected opaque entries: {:?}",
        report.storage.entries
    );
    let non_supported: Vec<_> = report
        .storage
        .entries
        .iter()
        .filter(|entry| entry.disposition != StorageExportDisposition::Supported)
        .collect();
    assert!(
        non_supported.is_empty(),
        "{label}: entries not Supported: {non_supported:?}"
    );
}

fn collect_relative_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push(rel);
            }
        }
    }
    out.sort();
    out
}

#[test]
fn issue_1075_uncontrolled_property_state_0_matches_control_byte_for_byte() {
    let cases = [
        ("Catalog-b69601f4-0", "Catalogs/Item.xml"),
        ("DataProcessor-3e8c558e-0", "DataProcessors/Item.xml"),
        ("CommonPicture-475defa1-0", "CommonPictures/Item.xml"),
        ("DefinedType-b1053250-0", "DefinedTypes/Item.xml"),
        ("Document-367b60f5-0", "Documents/Item.xml"),
        (
            "AccumulationRegister-367b60f5-0",
            "AccumulationRegisters/Item.xml",
        ),
        ("CommonTemplate-84bb2ea5-0", "CommonTemplates/Item.xml"),
        ("Report-4f4cf10a-0", "Reports/Item.xml"),
        ("Subsystem-58e51e5d-0", "Subsystems/Item.xml"),
        ("BusinessProcess-b69601f3-0", "BusinessProcesses/Item.xml"),
        ("Enum-b69601f5-0", "Enums/Item.xml"),
        (
            "InformationRegister-5b0405ec-0",
            "InformationRegisters/Item.xml",
        ),
        ("Command", "Documents/Item.xml"),
    ];

    for (case, object_xml) in cases {
        let control_dir = TempDirectory::new(&format!("{case}-ctrl"));
        let control = export_cfe(&format!("{case}/control.cfe"), control_dir.path());
        assert_all_supported(&control, &format!("{case}/control"));

        let probe_dir = TempDirectory::new(&format!("{case}-probe"));
        let probe = export_cfe(&format!("{case}/probe.cfe"), probe_dir.path());
        assert_all_supported(&probe, &format!("{case}/probe"));

        let control_files = collect_relative_files(control_dir.path());
        let probe_files = collect_relative_files(probe_dir.path());
        assert_eq!(
            probe_files, control_files,
            "{case}: exported file set differs"
        );
        assert!(
            probe_files.iter().any(|path| path == object_xml),
            "{case}: missing expected object XML {object_xml} in {probe_files:?}"
        );
        for rel in &control_files {
            let ctrl_bytes = fs::read(control_dir.path().join(rel)).unwrap();
            let probe_bytes = fs::read(probe_dir.path().join(rel)).unwrap();
            assert_eq!(
                probe_bytes, ctrl_bytes,
                "{case}: {rel} differs between control and state-0 probe"
            );
        }
    }

    // Adopted Subsystem without 7f676314 still exports CommandInterface Extended.
    let sub_dir = TempDirectory::new("sub-ci-check");
    let sub = export_cfe("Subsystem-58e51e5d-0/probe.cfe", sub_dir.path());
    assert_all_supported(&sub, "Subsystem-58e51e5d-0/probe");
    let sub_xml = fs::read_to_string(sub_dir.path().join("Subsystems/Item.xml")).unwrap();
    assert!(
        sub_xml.contains(
            "<xr:Property>CommandInterface</xr:Property>\r\n\t\t\t\t<xr:State>Extended</xr:State>"
        ),
        "expected CommandInterface Extended state in Subsystems/Item.xml:\n{sub_xml}"
    );
}

#[test]
fn issue_1075_extended_configuration_object_state_0_omits_link_element() {
    let cases = [
        (
            "Catalog-link",
            "Catalogs/Item.xml",
            "00000000-0000-4000-8000-000000000028",
            false,
        ),
        (
            "Report-link",
            "Reports/Item.xml",
            "00000000-0000-4000-8000-000000000028",
            false,
        ),
        (
            "Enum-link",
            "Enums/Item.xml",
            "00000000-0000-4000-8000-000000000028",
            false,
        ),
        (
            "Task-link",
            "Tasks/Item.xml",
            "00000000-0000-4000-8000-000000000028",
            false,
        ),
        (
            "Language-link",
            "Languages/Russian.xml",
            "00000000-0000-4000-8000-000000000029",
            false,
        ),
        (
            "EnumValue-link",
            "Enums/Item.xml",
            "00000000-0000-4000-8000-000000000052",
            true,
        ),
        (
            "Attribute-link",
            "Documents/Item.xml",
            "00000000-0000-4000-8000-000000000052",
            true,
        ),
    ];

    for (case, object_xml, dropped_uuid, has_parent_link) in cases {
        let control_dir = TempDirectory::new(&format!("{case}-ctrl"));
        let control = export_cfe(&format!("{case}/control.cfe"), control_dir.path());
        assert_all_supported(&control, &format!("{case}/control"));

        let probe_dir = TempDirectory::new(&format!("{case}-probe"));
        let probe = export_cfe(&format!("{case}/probe.cfe"), probe_dir.path());
        assert_all_supported(&probe, &format!("{case}/probe"));

        let ctrl_text = fs::read_to_string(control_dir.path().join(object_xml)).unwrap();
        let probe_text = fs::read_to_string(probe_dir.path().join(object_xml)).unwrap();
        let expected_line =
            format!("<ExtendedConfigurationObject>{dropped_uuid}</ExtendedConfigurationObject>");
        assert!(
            ctrl_text.contains(&expected_line),
            "{case}: control should contain {expected_line}"
        );
        assert!(
            !probe_text.contains(&expected_line),
            "{case}: probe should omit {expected_line}, got:\n{probe_text}"
        );
        if has_parent_link {
            assert!(
                probe_text.contains(
                    "<ExtendedConfigurationObject>00000000-0000-4000-8000-000000000028</ExtendedConfigurationObject>"
                ),
                "{case}: parent object link must remain in probe:\n{probe_text}"
            );
        }

        // Removing the single <ExtendedConfigurationObject> line from control must
        // reproduce probe byte-for-byte.
        let expected_probe: String = ctrl_text
            .split("\r\n")
            .filter(|line| !line.contains(&expected_line))
            .collect::<Vec<_>>()
            .join("\r\n");
        assert_eq!(
            probe_text, expected_probe,
            "{case}: probe XML must differ from control only by omitting {expected_line}"
        );
    }
}

#[test]
fn issue_1075_return_values_reuse_state_0_omits_property_line() {
    let control_dir = TempDirectory::new("rvr-ctrl");
    let control = export_cfe("ReturnValuesReuse/control.cfe", control_dir.path());
    assert_all_supported(&control, "ReturnValuesReuse/control");

    let probe_dir = TempDirectory::new("rvr-probe");
    let probe = export_cfe("ReturnValuesReuse/probe.cfe", probe_dir.path());
    assert_all_supported(&probe, "ReturnValuesReuse/probe");

    let ctrl_xml =
        fs::read_to_string(control_dir.path().join("CommonModules/ExampleModule.xml")).unwrap();
    let probe_xml =
        fs::read_to_string(probe_dir.path().join("CommonModules/ExampleModule.xml")).unwrap();
    assert!(ctrl_xml.contains("<ReturnValuesReuse>DontUse</ReturnValuesReuse>"));
    assert!(!probe_xml.contains("ReturnValuesReuse"));

    let expected_probe: String = ctrl_xml
        .split("\r\n")
        .filter(|line| !line.contains("<ReturnValuesReuse>DontUse</ReturnValuesReuse>"))
        .collect::<Vec<_>>()
        .join("\r\n");
    assert_eq!(probe_xml, expected_probe);
}

#[test]
fn issue_1075_unknown_guid_unknown_state_and_unverified_controlled_state_fail_closed() {
    // 1. Unknown property GUID in state 0 must fail closed.
    let unknown_guid_dir = TempDirectory::new("neg-unknown-guid");
    let unknown_guid = export_cfe("negative/unknown-guid-state-0.cfe", unknown_guid_dir.path());
    assert_eq!(unknown_guid.storage.failed, 1);
    assert!(!unknown_guid_dir.path().join("Catalogs/Item.xml").exists());
    let entry = unknown_guid
        .storage
        .entries
        .iter()
        .find(|entry| entry.logical_name == "00000000-0000-4000-8000-00000000001e")
        .expect("Catalog entry in report");
    assert_eq!(entry.disposition, StorageExportDisposition::Failed);
    let msg = entry.message.as_deref().unwrap_or("");
    assert!(
        msg.contains("unexpected uncontrolled property aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"),
        "expected explicit fail-closed diagnostic for unknown GUID in state 0, got: {msg}"
    );

    // 2. Known property GUID with unknown state 99 must fail closed.
    let unknown_state_dir = TempDirectory::new("neg-unknown-state-99");
    let unknown_state = export_cfe("negative/unknown-state-99.cfe", unknown_state_dir.path());
    assert!(
        unknown_state.storage.failed > 0 || unknown_state.storage.opaque > 0,
        "unknown state 99 must not export cleanly: {:?}",
        unknown_state.storage.entries
    );
    assert!(!unknown_state_dir.path().join("Catalogs/Item.xml").exists());

    // 3. State-0-only GUID placed in controlled state 2 must stay fail-closed.
    let unverified_dir = TempDirectory::new("neg-unverified-state-2");
    let unverified = export_cfe(
        "negative/unverified-controlled-state-2.cfe",
        unverified_dir.path(),
    );
    assert_eq!(unverified.storage.failed, 1);
    assert!(
        !unverified_dir
            .path()
            .join("CommonPictures/Item.xml")
            .exists()
    );
    let entry = unverified
        .storage
        .entries
        .iter()
        .find(|entry| entry.logical_name == "00000000-0000-4000-8000-00000000001e")
        .expect("CommonPicture entry in report");
    assert_eq!(entry.disposition, StorageExportDisposition::Failed);
    let msg = entry.message.as_deref().unwrap_or("");
    assert!(
        msg.contains("475defa1-3251-4561-b313-24639a93ed63")
            && msg.contains("extension export does not know"),
        "expected fail-closed diagnostic for unverified controlled state 2, got: {msg}"
    );
}
