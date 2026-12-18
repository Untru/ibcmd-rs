//! Integration regressions for legacy metadata record upgrades:
//! - #1286: `ChartOfCharacteristicTypes` legacy owner record `32/56 -> 34/59`
//!   and DCS `TypeId` resolution.
//! - #1290: `Task` `AddressingAttribute` legacy wrapper `3/5 -> 4/6` and
//!   business-process `Flowchart.xml` addressing resolution.

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use ibcmd_cf::{
    archive::decode_packed_archive,
    export::StorageExportDisposition,
    payload::{PayloadEncoding, decode_payload, encode_payload},
};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_dump::mssql_dump::{
    StorageImageSourceExportReport, export_packed_cf_archive_to_source,
    export_packed_entries_to_source,
};
use ibcmd_platform_spec::legacy_version::InfobaseConfigSourceVersion;

const CCT_REF_TYPE_ID: &str = "e9486354-d456-4d84-a4d7-cf3d43133cab";
const UNKNOWN_TYPE_ID: &str = "11111111-2222-4333-8444-555555555555";
const CCT_DCS_ENTRY: &str = "12d06492-f1b7-5107-baff-1b7e17e1a3cb.0";

const TASK_ADDRESSING_ATTR_ID: &str = "d7a524af-7a27-408e-9961-8af2a72e36f7";
const MISSING_ADDRESSING_ATTR_ID: &str = "22222222-3333-4444-8555-666666666666";
const FLOWCHART_ENTRY: &str = "ae5d11d4-ed34-4889-9052-f5f181d2b13a.7";

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new(label: &str) -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ibcmd-v009-{label}-{}-{nonce}-{}",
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

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/cf/legacy-record-upgrades")
        .join(name)
}

fn export_fixture(name: &str, out: &Path) -> StorageImageSourceExportReport {
    let bytes = fs::read(fixture_path(name)).unwrap();
    let archive = decode_packed_archive(
        Cursor::new(bytes),
        ResourceLimits::default(),
        StorageProfileId::parse("cf-format15").unwrap(),
    )
    .unwrap();
    export_packed_cf_archive_to_source(archive, out, true, InfobaseConfigSourceVersion::V2_20)
        .unwrap()
}

fn export_fixture_with_replaced_bytes(
    name: &str,
    entry_name: &str,
    from: &[u8],
    to: &[u8],
    out: &Path,
) -> StorageImageSourceExportReport {
    assert_eq!(
        from.len(),
        to.len(),
        "in-place replacement preserves any binary length prefixes"
    );
    let bytes = fs::read(fixture_path(name)).unwrap();
    let archive = decode_packed_archive(
        Cursor::new(bytes),
        ResourceLimits::default(),
        StorageProfileId::parse("cf-format15").unwrap(),
    )
    .unwrap();
    let (_, source_profile, raw_entries) = archive.into_parts();
    let mut replaced = false;
    let entries: Vec<(String, Vec<u8>)> = raw_entries
        .into_iter()
        .map(|entry| {
            let (logical_name, payload) = entry.into_parts();
            if logical_name != entry_name {
                return (logical_name, payload);
            }
            let mut decoded = decode_payload(
                PayloadEncoding::RawDeflate,
                &payload,
                ResourceLimits::default(),
            )
            .unwrap()
            .into_bytes();
            let pos = decoded
                .windows(from.len())
                .position(|window| window == from)
                .unwrap_or_else(|| panic!("pattern not found in entry {entry_name}"));
            decoded[pos..pos + from.len()].copy_from_slice(to);
            replaced = true;
            let repacked = encode_payload(
                PayloadEncoding::RawDeflate,
                &decoded,
                ResourceLimits::default(),
            )
            .unwrap();
            (logical_name, repacked)
        })
        .collect();
    assert!(replaced, "entry {entry_name} not found in fixture {name}");
    export_packed_entries_to_source(
        source_profile.as_str(),
        entries,
        out,
        true,
        InfobaseConfigSourceVersion::V2_20,
        None,
    )
    .unwrap()
}

fn assert_all_metadata_entries_supported(report: &StorageImageSourceExportReport, label: &str) {
    assert_eq!(
        report.storage.failed, 0,
        "{label} failed entries: {:?}",
        report.storage.entries
    );
    let non_supported: Vec<_> = report
        .storage
        .entries
        .iter()
        .filter(|entry| {
            !matches!(entry.logical_name.as_str(), "root" | "version" | "versions")
                && entry.disposition != StorageExportDisposition::Supported
        })
        .collect();
    assert!(
        non_supported.is_empty(),
        "{label} non-service entries were not Supported: {non_supported:?}"
    );
}

#[test]
fn cct_32_56_legacy_and_34_59_control_resolve_dcs_ref_type_identically() {
    let control_dir = TempDirectory::new("cct-control");
    let legacy_dir = TempDirectory::new("cct-legacy");

    let control_report = export_fixture("cct-34-59-control.cf", control_dir.path());
    let legacy_report = export_fixture("cct-32-56-legacy.cf", legacy_dir.path());

    assert_all_metadata_entries_supported(&control_report, "cct-control");
    assert_all_metadata_entries_supported(&legacy_report, "cct-legacy");

    let control_cct = fs::read_to_string(
        control_dir
            .path()
            .join("ChartsOfCharacteristicTypes/FixtureTypes.xml"),
    )
    .unwrap();
    let legacy_cct = fs::read_to_string(
        legacy_dir
            .path()
            .join("ChartsOfCharacteristicTypes/FixtureTypes.xml"),
    )
    .unwrap();
    assert!(
        control_cct.contains("ChartOfCharacteristicTypesRef.FixtureTypes"),
        "missing Ref GeneratedType in control CCT XML:\n{control_cct}"
    );
    assert!(
        control_cct.contains(&format!("<xr:TypeId>{CCT_REF_TYPE_ID}</xr:TypeId>")),
        "missing expected Ref TypeId in control CCT XML:\n{control_cct}"
    );
    assert_eq!(
        legacy_cct, control_cct,
        "legacy 32/56 CCT XML must match control 34/59 CCT XML"
    );

    let control_dcs = fs::read_to_string(
        control_dir
            .path()
            .join("CommonTemplates/ExampleTable/Ext/Template.xml"),
    )
    .unwrap();
    let legacy_dcs = fs::read_to_string(
        legacy_dir
            .path()
            .join("CommonTemplates/ExampleTable/Ext/Template.xml"),
    )
    .unwrap();
    assert!(
        control_dcs.contains("ChartOfCharacteristicTypesRef.FixtureTypes"),
        "expected resolved DCS field type in control Template.xml:\n{control_dcs}"
    );
    assert_eq!(
        legacy_dcs, control_dcs,
        "legacy 32/56 DCS Template.xml must match control 34/59 Template.xml"
    );

    let control_coa = fs::read_to_string(
        control_dir
            .path()
            .join("ChartsOfAccounts/FixtureAccounts.xml"),
    )
    .unwrap();
    let legacy_coa = fs::read_to_string(
        legacy_dir
            .path()
            .join("ChartsOfAccounts/FixtureAccounts.xml"),
    )
    .unwrap();
    assert_eq!(
        legacy_coa, control_coa,
        "7-collection ChartOfAccounts (tag 32, 57 fields) must stay untouched"
    );
}

#[test]
fn cct_dcs_genuinely_unknown_type_id_still_fails() {
    let out = TempDirectory::new("cct-unknown-typeid");
    let report = export_fixture_with_replaced_bytes(
        "cct-32-56-legacy.cf",
        CCT_DCS_ENTRY,
        CCT_REF_TYPE_ID.as_bytes(),
        UNKNOWN_TYPE_ID.as_bytes(),
        out.path(),
    );

    assert!(
        out.path()
            .join("ChartsOfCharacteristicTypes/FixtureTypes.xml")
            .exists(),
        "valid legacy CCT owner should still export when DCS references an unknown TypeId"
    );
    assert_eq!(
        report.storage.failed, 1,
        "entries: {:?}",
        report.storage.entries
    );
    let failed_entry = report
        .storage
        .entries
        .iter()
        .find(|entry| entry.logical_name == CCT_DCS_ENTRY)
        .expect("DCS entry in report");
    assert_eq!(failed_entry.disposition, StorageExportDisposition::Failed);
    let message = failed_entry.message.as_deref().unwrap_or("");
    assert!(
        message.contains(UNKNOWN_TYPE_ID)
            && message.contains("has no configuration type-index resolution"),
        "unexpected failure diagnostic: {message}"
    );
}

#[test]
fn task_addressing_attribute_3_5_legacy_and_4_6_modern_resolve_flowchart_identically() {
    let modern_dir = TempDirectory::new("task-modern");
    let legacy_dir = TempDirectory::new("task-legacy");

    let modern_report = export_fixture("task-addressing-4-6-modern.cf", modern_dir.path());
    let legacy_report = export_fixture("task-addressing-3-5-legacy.cf", legacy_dir.path());

    assert_all_metadata_entries_supported(&modern_report, "task-modern");
    assert_all_metadata_entries_supported(&legacy_report, "task-legacy");

    let modern_task = fs::read_to_string(modern_dir.path().join("Tasks/ExampleTask.xml")).unwrap();
    let legacy_task = fs::read_to_string(legacy_dir.path().join("Tasks/ExampleTask.xml")).unwrap();
    assert!(
        modern_task.contains("<Name>RouteRole</Name>"),
        "missing RouteRole addressing attribute in modern Task XML:\n{modern_task}"
    );
    assert_eq!(
        legacy_task, modern_task,
        "legacy 3/5 Task XML must match modern 4/6 Task XML"
    );

    let modern_flowchart = fs::read_to_string(
        modern_dir
            .path()
            .join("BusinessProcesses/ExampleProcess/Ext/Flowchart.xml"),
    )
    .unwrap();
    let legacy_flowchart = fs::read_to_string(
        legacy_dir
            .path()
            .join("BusinessProcesses/ExampleProcess/Ext/Flowchart.xml"),
    )
    .unwrap();
    assert!(
        modern_flowchart.contains(
            r#"<AddressingAttribute ref="Task.ExampleTask.AddressingAttribute.RouteRole">"#
        ),
        "expected resolved AddressingAttribute ref in modern Flowchart.xml:\n{modern_flowchart}"
    );
    assert_eq!(
        legacy_flowchart, modern_flowchart,
        "legacy 3/5 Flowchart.xml must match modern 4/6 Flowchart.xml"
    );
}

#[test]
fn task_flowchart_missing_addressing_attribute_still_fails() {
    let out = TempDirectory::new("task-missing-attr");
    let report = export_fixture_with_replaced_bytes(
        "task-addressing-3-5-legacy.cf",
        FLOWCHART_ENTRY,
        TASK_ADDRESSING_ATTR_ID.as_bytes(),
        MISSING_ADDRESSING_ATTR_ID.as_bytes(),
        out.path(),
    );

    assert!(
        out.path().join("Tasks/ExampleTask.xml").exists(),
        "valid legacy Task should still export when Flowchart references a missing addressing attribute"
    );
    assert_eq!(
        report.storage.failed, 1,
        "entries: {:?}",
        report.storage.entries
    );
    let failed_entry = report
        .storage
        .entries
        .iter()
        .find(|entry| entry.logical_name == FLOWCHART_ENTRY)
        .expect("Flowchart entry in report");
    assert_eq!(failed_entry.disposition, StorageExportDisposition::Failed);
    let message = failed_entry.message.as_deref().unwrap_or("");
    assert!(
        message.contains("failed to extract business process flowchart"),
        "unexpected failure diagnostic: {message}"
    );
}
