//! Integration regressions for Batch B (v0.1.0 CFE export sweep):
//! - #1310 + c02: independent `HomePageWorkArea`, `Logo`, `Splash` root blocks
//! - #1311 + #1315 + c01: adopted property GUID rules (`DefaultFolderForm`,
//!   `DefaultFolderChoiceForm`, `Task.NumberLength`, `CCT.ObjectModule`,
//!   `DataProcessor.DefaultForm`, `Table.ExpressionInDataSource`,
//!   `ChartOfAccounts.Predefined`)
//! - #1312: CFE legacy record versions (`DataProcessor 16`, `CCT 33`,
//!   `Catalog 54`, and `Constant 14` with synthesized ValueKey ids)
//! - #1313: `Catalog` v57 with tabular section wrapper v1 `{1,{11,...},0}`
//!   (and fail-closed invalid modern precision)
//! - #1314: adopted CCT `.7` empty predefined-data stream native omission
//!   (and fail-closed malformed `.7` stream)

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
            "ibcmd-v010-cfe-{label}-{}-{nonce}-{}",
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
        .join("../../tests/fixtures/v010_cfe")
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

#[test]
fn issue_1310_and_c02_root_ext_assets_export_independently_in_platform_order() {
    let control_dir = TempDirectory::new("1310-control");
    let control = export_cfe("issue_1310/Header68/control.cfe", control_dir.path());
    assert_all_supported(&control, "1310-control");
    assert!(control_dir.path().join("Configuration.xml").exists());

    // #1310: 1 of 3 (HomePageWorkArea only) on header marker 68.
    let probe_dir = TempDirectory::new("1310-probe");
    let probe = export_cfe("issue_1310/Header68/probe.cfe", probe_dir.path());
    assert_all_supported(&probe, "1310-probe");
    let probe_xml = fs::read_to_string(probe_dir.path().join("Configuration.xml")).unwrap();
    assert!(
        probe_xml.contains("<xr:Property>HomePageWorkArea</xr:Property>")
            && probe_xml.contains("<xr:State>Extended</xr:State>"),
        "expected HomePageWorkArea Extended state:\n{probe_xml}"
    );
    assert!(!probe_xml.contains("<xr:Property>Logo</xr:Property>"));
    assert!(!probe_xml.contains("<xr:Property>Splash</xr:Property>"));

    // c02: 2 of 3 (Logo + HomePageWorkArea stored out of order) export in platform order.
    let two_dir = TempDirectory::new("c02-two-of-three");
    let two = export_cfe("c02_root_ext_assets/two_of_three.cfe", two_dir.path());
    assert_all_supported(&two, "c02-two-of-three");
    let two_xml = fs::read_to_string(two_dir.path().join("Configuration.xml")).unwrap();
    let hp = two_xml
        .find("<xr:Property>HomePageWorkArea</xr:Property>")
        .expect("HomePageWorkArea state");
    let logo = two_xml
        .find("<xr:Property>Logo</xr:Property>")
        .expect("Logo state");
    assert!(hp < logo, "HomePageWorkArea must precede Logo:\n{two_xml}");
    assert!(!two_xml.contains("<xr:Property>Splash</xr:Property>"));

    // All 3 stored in reverse order (Splash, Logo, HomePageWorkArea) export in platform order.
    let all_dir = TempDirectory::new("c02-all-three");
    let all = export_cfe(
        "c02_root_ext_assets/all_three_reordered.cfe",
        all_dir.path(),
    );
    assert_all_supported(&all, "c02-all-three");
    let all_xml = fs::read_to_string(all_dir.path().join("Configuration.xml")).unwrap();
    let hp = all_xml
        .find("<xr:Property>HomePageWorkArea</xr:Property>")
        .expect("HomePageWorkArea state");
    let logo = all_xml
        .find("<xr:Property>Logo</xr:Property>")
        .expect("Logo state");
    let splash = all_xml
        .find("<xr:Property>Splash</xr:Property>")
        .expect("Splash state");
    assert!(
        hp < logo && logo < splash,
        "expected HomePageWorkArea < Logo < Splash:\n{all_xml}"
    );
}

#[test]
fn issue_1311_adopted_property_guids_export_cleanly() {
    let cases = [
        (
            "issue_1311/Catalog-b69601f4-3",
            "Catalogs/Item.xml",
            "<DefaultFolderForm/>",
        ),
        (
            "issue_1311/Catalog-2b191b80-3",
            "Catalogs/Item.xml",
            "<DefaultFolderChoiceForm/>",
        ),
        (
            "issue_1311/Task-490eb6bd-2",
            "Tasks/Item.xml",
            "<NumberLength>9</NumberLength>",
        ),
        (
            "issue_1311/ChartOfCharacteristicType-a637f77f-3",
            "ChartsOfCharacteristicTypes/Item.xml",
            "<xr:Property>ObjectModule</xr:Property>",
        ),
        (
            "issue_1311/DataProcessor-3e8c558e-3",
            "DataProcessors/Item.xml",
            "<DefaultForm/>",
        ),
    ];

    for (dir, output_rel, expected_fragment) in cases {
        let control_dir = TempDirectory::new("1311-ctrl");
        let control = export_cfe(&format!("{dir}/control.cfe"), control_dir.path());
        assert_all_supported(&control, &format!("{dir}/control"));

        let probe_dir = TempDirectory::new("1311-probe");
        let probe = export_cfe(&format!("{dir}/probe.cfe"), probe_dir.path());
        assert_all_supported(&probe, &format!("{dir}/probe"));

        let xml = fs::read_to_string(probe_dir.path().join(output_rel))
            .unwrap_or_else(|e| panic!("{dir}: read {output_rel}: {e}"));
        assert!(
            xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
            "{dir}: missing Adopted marker:\n{xml}"
        );
        assert!(
            xml.contains("<ExtendedConfigurationObject>00000000-0000-4000-8000-000000000028</ExtendedConfigurationObject>"),
            "{dir}: missing ExtendedConfigurationObject:\n{xml}"
        );
        assert!(
            xml.contains(expected_fragment),
            "{dir}: expected `{expected_fragment}` in {output_rel}:\n{xml}"
        );
    }
}

#[test]
fn issue_1315_adopted_eds_table_expression_in_data_source_exports() {
    let control_dir = TempDirectory::new("1315-control");
    let control = export_cfe(
        "issue_1315/ExternalDataSource/control.cfe",
        control_dir.path(),
    );
    assert_all_supported(&control, "1315-control");

    let probe_dir = TempDirectory::new("1315-probe");
    let probe = export_cfe("issue_1315/ExternalDataSource/probe.cfe", probe_dir.path());
    assert_all_supported(&probe, "1315-probe");

    let table_xml = fs::read_to_string(
        probe_dir
            .path()
            .join("ExternalDataSources/Item/Tables/RemoteTable.xml"),
    )
    .unwrap();
    assert!(
        table_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{table_xml}"
    );
    assert!(
        table_xml.contains("<ExtendedConfigurationObject>00000000-0000-4000-8000-00000000002d</ExtendedConfigurationObject>"),
        "{table_xml}"
    );
    assert!(
        table_xml.contains("<ExpressionInDataSource"),
        "expected ExpressionInDataSource in RemoteTable.xml:\n{table_xml}"
    );
}

#[test]
fn c01_adopted_chart_of_accounts_predefined_block_exports() {
    let control_dir = TempDirectory::new("c01-control");
    let control = export_cfe("c01_coa_predefined/control.cfe", control_dir.path());
    assert_all_supported(&control, "c01-control");

    let probe_dir = TempDirectory::new("c01-probe");
    let probe = export_cfe("c01_coa_predefined/probe.cfe", probe_dir.path());
    assert_all_supported(&probe, "c01-probe");

    let coa_xml =
        fs::read_to_string(probe_dir.path().join("ChartsOfAccounts/MainChart.xml")).unwrap();
    assert!(
        coa_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{coa_xml}"
    );
    assert!(
        coa_xml.contains("<xr:Property>Predefined</xr:Property>")
            && coa_xml.contains("<xr:State>Extended</xr:State>"),
        "expected Predefined Extended state in MainChart.xml:\n{coa_xml}"
    );
    assert!(
        coa_xml.contains("<ExtendedConfigurationObject>00000000-0000-4000-8000-000000000028</ExtendedConfigurationObject>"),
        "{coa_xml}"
    );
}

#[test]
fn issue_1312_legacy_dataprocessor_catalog_cct_export_and_constant_14_exports() {
    for (name, output_rel) in [
        ("DataProcessor", "DataProcessors/Item.xml"),
        ("Catalog", "Catalogs/Item.xml"),
        (
            "ChartOfCharacteristicType",
            "ChartsOfCharacteristicTypes/Item.xml",
        ),
    ] {
        let control_dir = TempDirectory::new(&format!("1312-{name}-ctrl"));
        let control = export_cfe(
            &format!("issue_1312/{name}/control.cfe"),
            control_dir.path(),
        );
        assert_all_supported(&control, &format!("1312-{name}-control"));

        let probe_dir = TempDirectory::new(&format!("1312-{name}-probe"));
        let probe = export_cfe(&format!("issue_1312/{name}/probe.cfe"), probe_dir.path());
        assert_all_supported(&probe, &format!("1312-{name}-probe"));

        let control_xml = fs::read_to_string(control_dir.path().join(output_rel)).unwrap();
        let probe_xml = fs::read_to_string(probe_dir.path().join(output_rel)).unwrap();
        assert_eq!(
            probe_xml, control_xml,
            "legacy {name} XML must match control XML"
        );
    }

    // Constant 16 (control) exports cleanly; Constant 14 (probe) synthesizes
    // its missing ValueKey ids and matches the control outside that block.
    let const_ctrl_dir = TempDirectory::new("1312-const-ctrl");
    let const_ctrl = export_cfe("issue_1312/Constant/control.cfe", const_ctrl_dir.path());
    assert_all_supported(&const_ctrl, "1312-const-control");
    let control_path = const_ctrl_dir.path().join("Constants/Item.xml");
    assert!(control_path.exists());
    let control_xml = fs::read_to_string(&control_path).unwrap();

    let const_probe_dir = TempDirectory::new("1312-const-probe");
    let const_probe = export_cfe("issue_1312/Constant/probe.cfe", const_probe_dir.path());
    assert_all_supported(&const_probe, "1312-const-probe");
    assert!(const_probe_dir.path().join("Configuration.xml").exists());
    let probe_path = const_probe_dir.path().join("Constants/Item.xml");
    assert!(
        probe_path.exists(),
        "Constant 14 must be exported, not stubbed"
    );
    let probe_xml = fs::read_to_string(&probe_path).unwrap();
    assert!(probe_xml.contains("ConstantValueKey.Item"), "{probe_xml}");
    let strip_value_key = |xml: &str| {
        let mut out = String::new();
        let mut skipping = false;
        for line in xml.lines() {
            if line.contains("<xr:GeneratedType name=\"ConstantValueKey.") {
                skipping = true;
                continue;
            }
            if skipping {
                if line.contains("</xr:GeneratedType>") {
                    skipping = false;
                }
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
        out
    };
    assert_eq!(
        strip_value_key(&probe_xml),
        strip_value_key(&control_xml),
        "Constant 14 must match Constant 16 outside the synthesized ValueKey block"
    );
}

#[test]
fn issue_1313_catalog_v57_tabular_section_wrapper_v1_exports_and_invalid_precision_fails_closed() {
    let control_dir = TempDirectory::new("1313-control");
    let control = export_cfe("issue_1313/Catalog/control.cfe", control_dir.path());
    assert_all_supported(&control, "1313-control");

    let probe_dir = TempDirectory::new("1313-probe");
    let probe = export_cfe("issue_1313/Catalog/probe.cfe", probe_dir.path());
    assert_all_supported(&probe, "1313-probe");

    let control_xml = fs::read_to_string(control_dir.path().join("Catalogs/Item.xml")).unwrap();
    let probe_xml = fs::read_to_string(probe_dir.path().join("Catalogs/Item.xml")).unwrap();
    assert!(
        probe_xml.contains(r#"<TabularSection uuid="00000000-0000-4000-8000-000000000051">"#),
        "missing tabular section in probe XML:\n{probe_xml}"
    );
    assert!(
        probe_xml.contains("<Name>Items</Name>"),
        "missing tabular section name in probe XML:\n{probe_xml}"
    );
    assert_eq!(
        probe_xml, control_xml,
        "adopted tabular section with inherited LineNumberLength must match control XML"
    );

    // Negative: modern wrapper v2 with out-of-range precision 4 must fail closed
    // (never fall back to legacy v1 default).
    let invalid_dir = TempDirectory::new("1313-invalid");
    let invalid = export_cfe(
        "issue_1313/Catalog/invalid_precision.cfe",
        invalid_dir.path(),
    );
    assert!(!invalid_dir.path().join("Catalogs/Item.xml").exists());
    assert_eq!(invalid.storage.failed, 1);
    assert_eq!(invalid.storage.opaque, 0);
    let catalog_entry = invalid
        .storage
        .entries
        .iter()
        .find(|entry| entry.logical_name == "00000000-0000-4000-8000-00000000001e")
        .expect("Catalog entry in report");
    assert_eq!(catalog_entry.disposition, StorageExportDisposition::Failed);
    assert!(catalog_entry.outputs.is_empty());
}

#[test]
fn issue_1314_empty_cct_stream7_is_native_omission_and_malformed_fails_closed() {
    let control_dir = TempDirectory::new("1314-control");
    let control = export_cfe("issue_1314/Stream7/control.cfe", control_dir.path());
    assert_all_supported(&control, "1314-control");

    let probe_dir = TempDirectory::new("1314-probe");
    let probe = export_cfe("issue_1314/Stream7/probe.cfe", probe_dir.path());
    assert_all_supported(&probe, "1314-probe");
    assert!(
        probe_dir
            .path()
            .join("ChartsOfCharacteristicTypes/Item.xml")
            .exists()
    );
    assert!(
        !probe_dir
            .path()
            .join("ChartsOfCharacteristicTypes/Item/Ext/Predefined.xml")
            .exists(),
        "empty predefined-data stream must not emit Predefined.xml"
    );
    let stream7 = probe
        .storage
        .entries
        .iter()
        .find(|entry| entry.logical_name == "00000000-0000-4000-8000-00000000001e.7")
        .expect(".7 entry in report");
    assert_eq!(stream7.disposition, StorageExportDisposition::Supported);
    assert!(
        stream7.outputs.is_empty(),
        "empty .7 stream should have NativeOmission (empty outputs): {stream7:?}"
    );

    // Negative: a malformed known stream must fail, never count as a native omission.
    let malformed_dir = TempDirectory::new("1314-malformed");
    let malformed = export_cfe(
        "issue_1314/Stream7/malformed_stream7.cfe",
        malformed_dir.path(),
    );
    assert_eq!(malformed.storage.failed, 1);
    assert_eq!(malformed.storage.opaque, 0);
    let bad_stream7 = malformed
        .storage
        .entries
        .iter()
        .find(|entry| entry.logical_name == "00000000-0000-4000-8000-00000000001e.7")
        .expect("malformed .7 entry in report");
    assert_eq!(bad_stream7.disposition, StorageExportDisposition::Failed);
    assert!(bad_stream7.outputs.is_empty());
}
