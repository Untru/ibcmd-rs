//! Integration regressions for Batch A (SCHEME & MSSQL Scope):
//! - #1291: `Flowchart.xml` addressing attributes with missing/stale UUIDs and
//!   materialization of omitted declared task addressing attributes as `Nil`.
//! - #1292: `Flowchart.xml` addressing attribute string values (`{"S","..."}`).
//! - #1309: `mssql-dump-config --rows-dir ... --object ...` scoping of
//!   `source_assets`, `source_asset_diagnostics`, and discovery misses.

use std::{
    collections::BTreeSet,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use flate2::{Compression, write::DeflateEncoder};
use ibcmd_cf::{
    archive::decode_packed_archive,
    export::StorageExportDisposition,
    payload::{PayloadEncoding, decode_payload, encode_payload},
};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_dump::mssql_dump::{
    ConfigTable, DumpHooks, MoxelChartSeriesAutomaticName, SourceAssetCompletenessStatus,
    StorageImageSourceExportReport, args::MssqlDumpConfigArgs, dump_config_with,
    export_packed_cf_archive_to_source, export_packed_entries_to_source,
};
use ibcmd_platform_spec::legacy_version::InfobaseConfigSourceVersion;

const FLOWCHART_ENTRY: &str = "ae5d11d4-ed34-4889-9052-f5f181d2b13a.7";
const ROUTE_ROLE_UUID: &str = "d7a524af-7a27-408e-9961-8af2a72e36f7";
const PROBE_MARKER_UUID: &str = "90c06a30-cc75-4281-af6f-6caf901383c5";
const UNDECLARED_UUID: &str = "33333333-4444-4555-8666-777777777777";

const ROOT_UUID: &str = "00000000-0000-4000-8000-000000000001";
const CATALOG_UUID: &str = "00000000-0000-4000-8000-000000000002";
const COMMON_FORM_UUID: &str = "00000000-0000-4000-8000-000000000003";
const SECOND_CATALOG_UUID: &str = "00000000-0000-4000-8000-000000000006";
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new(label: &str) -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ibcmd-v010-scheme-{label}-{}-{nonce}-{}",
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
        .join("../../tests/fixtures/v010_scheme")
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

fn export_fixture_with_patched_entry(
    name: &str,
    entry_name: &str,
    patch: impl Fn(&str) -> String,
    out: &Path,
) -> StorageImageSourceExportReport {
    let bytes = fs::read(fixture_path(name)).unwrap();
    let archive = decode_packed_archive(
        Cursor::new(bytes),
        ResourceLimits::default(),
        StorageProfileId::parse("cf-format15").unwrap(),
    )
    .unwrap();
    let (_, source_profile, raw_entries) = archive.into_parts();
    let mut patched = false;
    let entries: Vec<(String, Vec<u8>)> = raw_entries
        .into_iter()
        .map(|entry| {
            let (logical_name, payload) = entry.into_parts();
            if logical_name != entry_name {
                return (logical_name, payload);
            }
            let decoded = decode_payload(
                PayloadEncoding::RawDeflate,
                &payload,
                ResourceLimits::default(),
            )
            .unwrap()
            .into_bytes();
            let text = String::from_utf8(decoded).unwrap();
            let updated = patch(&text);
            assert_ne!(updated, text, "patch produced no change in {entry_name}");
            patched = true;
            let repacked = encode_payload(
                PayloadEncoding::RawDeflate,
                updated.as_bytes(),
                ResourceLimits::default(),
            )
            .unwrap();
            (logical_name, repacked)
        })
        .collect();
    assert!(patched, "entry {entry_name} not found in fixture {name}");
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
fn flowchart_missing_addressing_uuids_with_nil_match_control() {
    let control_dir = TempDirectory::new("fc-control");
    let missing_one_dir = TempDirectory::new("fc-missing-one");
    let missing_four_dir = TempDirectory::new("fc-missing-four");

    let control_report = export_fixture("flowchart-control.cf", control_dir.path());
    let missing_one_report = export_fixture("flowchart-missing-one.cf", missing_one_dir.path());
    let missing_four_report = export_fixture("flowchart-missing-four.cf", missing_four_dir.path());

    assert_all_metadata_entries_supported(&control_report, "flowchart-control");
    assert_all_metadata_entries_supported(&missing_one_report, "flowchart-missing-one");
    assert_all_metadata_entries_supported(&missing_four_report, "flowchart-missing-four");

    let rel = "BusinessProcesses/ExampleProcess/Ext/Flowchart.xml";
    let control_xml = fs::read_to_string(control_dir.path().join(rel)).unwrap();
    let missing_one_xml = fs::read_to_string(missing_one_dir.path().join(rel)).unwrap();
    let missing_four_xml = fs::read_to_string(missing_four_dir.path().join(rel)).unwrap();

    assert!(
        control_xml.contains(
            "<AddressingAttribute ref=\"Task.ExampleTask.AddressingAttribute.RouteRole\">\r\n\t\t\t\t\t\t<Value xsi:nil=\"true\"/>"
        ),
        "unexpected control Flowchart.xml:\n{control_xml}"
    );
    assert_eq!(missing_one_xml, control_xml);
    assert_eq!(missing_four_xml, control_xml);
}

#[test]
fn flowchart_string_addressing_attribute_and_stale_uuid_materialization() {
    let nil_dir = TempDirectory::new("fc-nil");
    let nil_extra_dir = TempDirectory::new("fc-nil-extra");
    let filled_control_dir = TempDirectory::new("fc-filled-control");
    let filled_replaced_dir = TempDirectory::new("fc-filled-replaced");
    let filled_extra_dir = TempDirectory::new("fc-filled-extra");

    for (fixture, dir) in [
        ("flowchart-nil.cf", &nil_dir),
        ("flowchart-nil-extra.cf", &nil_extra_dir),
        ("flowchart-filled-control.cf", &filled_control_dir),
        ("flowchart-filled-replaced.cf", &filled_replaced_dir),
        ("flowchart-filled-extra.cf", &filled_extra_dir),
    ] {
        let report = export_fixture(fixture, dir.path());
        assert_all_metadata_entries_supported(&report, fixture);
    }

    let rel = "BusinessProcesses/ExampleProcess/Ext/Flowchart.xml";
    let nil_xml = fs::read_to_string(nil_dir.path().join(rel)).unwrap();
    let nil_extra_xml = fs::read_to_string(nil_extra_dir.path().join(rel)).unwrap();
    let filled_control_xml = fs::read_to_string(filled_control_dir.path().join(rel)).unwrap();
    let filled_replaced_xml = fs::read_to_string(filled_replaced_dir.path().join(rel)).unwrap();
    let filled_extra_xml = fs::read_to_string(filled_extra_dir.path().join(rel)).unwrap();

    assert!(
        nil_xml.contains(
            "\t\t\t\t<AddressingAttributes>\r\n\
             \t\t\t\t\t<AddressingAttribute ref=\"Task.ExampleTask.AddressingAttribute.RouteRole\">\r\n\
             \t\t\t\t\t\t<Value xsi:nil=\"true\"/>\r\n\
             \t\t\t\t\t</AddressingAttribute>\r\n\
             \t\t\t\t\t<AddressingAttribute ref=\"Task.ExampleTask.AddressingAttribute.ProbeMarker\">\r\n\
             \t\t\t\t\t\t<Value xsi:nil=\"true\"/>\r\n\
             \t\t\t\t\t</AddressingAttribute>\r\n\
             \t\t\t\t</AddressingAttributes>"
        ),
        "unexpected nil Flowchart.xml:\n{nil_xml}"
    );
    assert_eq!(
        nil_extra_xml, nil_xml,
        "stale missing UUID with string value must not alter XML"
    );
    assert_eq!(
        filled_replaced_xml, nil_xml,
        "omitted declared ProbeMarker must be materialized as Nil in task declaration order"
    );
    assert!(!nil_extra_xml.contains("LOST_8941"));
    assert!(!filled_replaced_xml.contains("CHECK_4827"));

    assert!(
        filled_control_xml.contains(
            "\t\t\t\t<AddressingAttributes>\r\n\
             \t\t\t\t\t<AddressingAttribute ref=\"Task.ExampleTask.AddressingAttribute.RouteRole\">\r\n\
             \t\t\t\t\t\t<Value xsi:nil=\"true\"/>\r\n\
             \t\t\t\t\t</AddressingAttribute>\r\n\
             \t\t\t\t\t<AddressingAttribute ref=\"Task.ExampleTask.AddressingAttribute.ProbeMarker\">\r\n\
             \t\t\t\t\t\t<Value xsi:type=\"xs:string\">CHECK_4827</Value>\r\n\
             \t\t\t\t\t</AddressingAttribute>\r\n\
             \t\t\t\t</AddressingAttributes>"
        ),
        "unexpected filled-control Flowchart.xml:\n{filled_control_xml}"
    );
    assert_eq!(
        filled_extra_xml, filled_control_xml,
        "filled-extra.cf must match filled-control.cf byte-for-byte"
    );
    assert!(!filled_extra_xml.contains("LOST_8941"));
}

#[test]
fn flowchart_string_addressing_attribute_empty_and_xml_escaping() {
    let empty_dir = TempDirectory::new("fc-empty-string");
    let empty_report = export_fixture_with_patched_entry(
        "flowchart-filled-control.cf",
        FLOWCHART_ENTRY,
        |text| text.replace(r#"{"S","CHECK_4827"}"#, r#"{"S",""}"#),
        empty_dir.path(),
    );
    assert_all_metadata_entries_supported(&empty_report, "empty-string");
    let empty_xml = fs::read_to_string(
        empty_dir
            .path()
            .join("BusinessProcesses/ExampleProcess/Ext/Flowchart.xml"),
    )
    .unwrap();
    assert!(
        empty_xml.contains(
            "<AddressingAttribute ref=\"Task.ExampleTask.AddressingAttribute.ProbeMarker\">\r\n\t\t\t\t\t\t<Value xsi:type=\"xs:string\"/>"
        ),
        "empty string must emit self-closing xs:string tag:\n{empty_xml}"
    );

    let escaped_dir = TempDirectory::new("fc-escaped-string");
    let escaped_report = export_fixture_with_patched_entry(
        "flowchart-filled-control.cf",
        FLOWCHART_ENTRY,
        |text| text.replace(r#"{"S","CHECK_4827"}"#, r#"{"S","A & <B> ""Q"""}"#),
        escaped_dir.path(),
    );
    assert_all_metadata_entries_supported(&escaped_report, "escaped-string");
    let escaped_xml = fs::read_to_string(
        escaped_dir
            .path()
            .join("BusinessProcesses/ExampleProcess/Ext/Flowchart.xml"),
    )
    .unwrap();
    assert!(
        escaped_xml.contains("<Value xsi:type=\"xs:string\">A &amp; &lt;B&gt; \"Q\"</Value>"),
        "string value must unescape 1C quotes and escape XML entities:\n{escaped_xml}"
    );
}

#[test]
fn flowchart_malformed_or_duplicate_or_all_missing_addressing_attributes_fail_closed() {
    type PatchFn = fn(&str) -> String;
    let cases: [(&str, &str, PatchFn); 4] = [
        (
            "malformed-value-on-missing-uuid",
            "flowchart-nil-extra.cf",
            |text| text.replace(r#"{"S","LOST_8941"}"#, r#"{"S",123}"#),
        ),
        (
            "unsupported-value-kind-on-valid-uuid",
            "flowchart-filled-control.cf",
            |text| text.replace(r#"{"S","CHECK_4827"}"#, r#"{"X","BAD"}"#),
        ),
        (
            "all-declared-uuids-missing",
            "flowchart-missing-one.cf",
            |text| text.replace(ROUTE_ROLE_UUID, UNDECLARED_UUID),
        ),
        (
            "duplicate-resolved-attribute-ref",
            "flowchart-filled-control.cf",
            |text| text.replace(ROUTE_ROLE_UUID, PROBE_MARKER_UUID),
        ),
    ];

    for (label, fixture, patch) in cases {
        let out = TempDirectory::new(label);
        let report = export_fixture_with_patched_entry(fixture, FLOWCHART_ENTRY, patch, out.path());
        assert_eq!(
            report.storage.failed, 1,
            "{label} should fail Flowchart.xml export: {:?}",
            report.storage.entries
        );
        let failed = report
            .storage
            .entries
            .iter()
            .find(|entry| entry.logical_name == FLOWCHART_ENTRY)
            .expect("flowchart entry in report");
        assert_eq!(
            failed.disposition,
            StorageExportDisposition::Failed,
            "{label}: unexpected disposition"
        );
        assert!(
            !out.path()
                .join("BusinessProcesses/ExampleProcess/Ext/Flowchart.xml")
                .exists(),
            "{label}: failed Flowchart.xml must not be emitted"
        );
    }
}

fn synthetic_uid(index: u128) -> String {
    let bytes = (index | (4u128 << 76) | (2u128 << 62)).to_be_bytes();
    uuid::Uuid::from_bytes(bytes).to_string()
}

fn common_header(oid: &str, name: &str) -> String {
    format!("{{3,{{1,0,{oid}}},\"{name}\",{{0}},\"\",0,0,{ZERO_UUID},0}}")
}

fn write_deflated_row(rows_dir: &Path, key: &str, text: &str) {
    let mut raw = Vec::with_capacity(3 + text.len());
    raw.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    raw.extend_from_slice(text.as_bytes());
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw).unwrap();
    let packed = encoder.finish().unwrap();
    fs::write(rows_dir.join(format!("{key}__part0.bin")), packed).unwrap();
}

#[derive(Clone, Copy)]
enum ScopeFixtureMode {
    CatalogOnly,
    WithCommonFormDeclarationOnly,
    WithCommonFormAndLayout,
    WithTwoCatalogsOwningSameForm,
    WithOrphanUnregisteredForm,
}

fn build_catalog_row(oid: &str, name: &str, id_base: u128, owned_form: Option<&str>) -> String {
    let refs = "{1,{0,2,{\"#\",60ea359f-3a6e-48bb-8e71-d2a457572918,{-3}},{\"#\",60ea359f-3a6e-48bb-8e71-d2a457572918,{-2}}}}";
    let cat_ids: Vec<String> = (id_base..id_base + 8).map(synthetic_uid).collect();
    let form_collection = match owned_form {
        Some(form_uuid) => format!("{{fdf816d2-1ead-11d5-b975-0050bae0a95d,1,{form_uuid}}}"),
        None => "{fdf816d2-1ead-11d5-b975-0050bae0a95d,0}".to_string(),
    };
    let header = common_header(oid, name);
    format!(
        "{{1,{{57,{},{{0,{header}}},2,1,{{0,0}},1,1,1,0,9,1,25,1,{},1,{{0,0}},0,{},{},0,0,0,0,2,0,{refs},1,1,{},1,{{0,{{0}}}},2,{{1,{{0,0}}}},0,{{1,2,0}},0,0,0,0}},5,\
         {{3daea016-69b7-4ed4-9453-127911372fe6,0}},\
         {{4fe87c89-9ad4-43f6-9fdb-9dc83b3879c6,0}},\
         {{932159f9-95b2-4e76-a8dd-8849fe5c5ded,0}},\
         {{cf4abea7-37b2-11d4-940f-008048da11f9,0}},\
         {form_collection}}}",
        cat_ids.join(","),
        [ZERO_UUID; 10].join(","),
        synthetic_uid(id_base + 8),
        synthetic_uid(id_base + 9),
        ["{0}"; 6].join(","),
    )
}

fn build_scope_rows_dir(rows_dir: &Path, mode: ScopeFixtureMode) {
    fs::create_dir_all(rows_dir).unwrap();
    let owned_form =
        matches!(mode, ScopeFixtureMode::WithTwoCatalogsOwningSameForm).then_some(COMMON_FORM_UUID);
    let catalog = build_catalog_row(CATALOG_UUID, "Products", 10, owned_form);
    let types = "{2,{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1},{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}";
    let form_declaration = format!(
        "{{1,{{4,{{14,{},0,1,{types},0}},{{0}},{{0}},1}},0}}",
        common_header(COMMON_FORM_UUID, "Panel")
    );
    let layout = format!(
        "{{4,{{59,0,0,0,0,1,0,0,{ZERO_UUID},1,{{1,0}},1,0,1,1,1,0,1,0,{{0,1,0}},{{0}},1,\
         {{22,{{-1,02023637-7868-4a5f-8576-835a76e0c9ba}},0,0,0,9,\"CommandBar\",\
         {{1,0}},{{1,0}},0,1,0,0,0,2,2,{{4,4,{{0}},4}},{{8,3,0,1,100}},{{0,0,0}},1,\
         {{1,0,1,0}},0,1,0,0,0,3,3,0}},0,\"\",\"\",0,1,\"\",0,0,0,0,0,0,3,3,0,1,0,100,\
         1,1,0,0,0,{{59,0}},1,{{1,0}},{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},0,0,3,0,2,4,0,0,2,0}},\
         \"\",{{4,0,0,0,{{#base64:PFNldHRpbmdzIHhtbG5zPSJodHRwOi8vdjguMWMucnUvOC4xL2RhdGEtY29tcG9zaXRpb24tc3lzdGVtL3NldHRpbmdzIi8+}}}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},0,0}}"
    );

    let mut classes = match mode {
        ScopeFixtureMode::WithTwoCatalogsOwningSameForm => vec![format!(
            "{{cf4abea6-37b2-11d4-940f-008048da11f9,2,{CATALOG_UUID},{SECOND_CATALOG_UUID}}}"
        )],
        _ => vec![format!(
            "{{cf4abea6-37b2-11d4-940f-008048da11f9,1,{CATALOG_UUID}}}"
        )],
    };
    if matches!(
        mode,
        ScopeFixtureMode::WithCommonFormDeclarationOnly | ScopeFixtureMode::WithCommonFormAndLayout
    ) {
        classes.push(format!(
            "{{07ee8426-87f1-11d5-b99c-0050bae0a95d,1,{COMMON_FORM_UUID}}}"
        ));
    }
    let section = format!(
        "{{9fcd25a0-4822-11d4-9414-008048da11f9,{{6,{{1,{{{{1,0,{}}},{ZERO_UUID}}},{},{}}}}}}}",
        synthetic_uid(4),
        classes.len(),
        classes.join(","),
    );
    // All mobile functionality is disabled. The physical tables still
    // carry every mandatory key, including the Undefined permission.
    let keys = ibcmd_schema::metadata_record_upgrades::configuration_permission_map_order(
        false, false, false,
    );
    let mut permissions = vec![keys.len().to_string()];
    for key in keys {
        let key = match key {
            Some(id) => format!(
                "{{\"#\",{},{id}}}",
                ibcmd_format_schema::configuration_root::PERMISSION_CLASS_ID
            ),
            None => "{\"U\"}".to_owned(),
        };
        permissions.push(format!("{{{key},{{\"B\",0}}}}"));
    }
    let flags = (1..=38)
        .filter(|id| !matches!(id, 4 | 13..=15))
        .map(|id| format!("{{{id},0,0}}"))
        .collect::<Vec<_>>();
    let functionalities =
        ibcmd_schema::configuration_mobile::FUNCTIONALITIES.map(|(id, _)| format!("{{{id},0}}"));
    let settings = format!(
        "{{76,{{0,{}}},\"\",1,{},{},{},{},{},0,\"\",\"\",\"\",1,{{0,0}},1,{{0,0}},1,{},80501,{{0,0}},0,0,{ZERO_UUID},{ZERO_UUID},{ZERO_UUID},\
         {{1,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}}}},{ZERO_UUID},{ZERO_UUID},2,{ZERO_UUID},3,{{0,0}},{{{}}},2,\"\",80501,1,0,\
         {ZERO_UUID},{ZERO_UUID},{ZERO_UUID},1,{ZERO_UUID},{{2,{},{}}},{{0,0}},{{2,{},{},0}},{{0}},{ZERO_UUID},\"\",0,1,{{0}},1,0,3,0,{{0}},{{0}},0,1,1,{}}}",
        common_header(&synthetic_uid(5), "Example"),
        ["{0}"; 5].join(","),
        ZERO_UUID,
        ZERO_UUID,
        ZERO_UUID,
        ZERO_UUID,
        [ZERO_UUID; 4].join(","),
        permissions.join(","),
        flags.len(),
        flags.join(","),
        functionalities.len(),
        functionalities.join(","),
        [ZERO_UUID; 8].join(","),
    );
    let header = format!("{{9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,{settings},0}}}}");
    let extra_keys = [
        "e3687481-0a87-462c-a166-9f34594f9bba",
        "9de14907-ec23-4a07-96f0-85521cb6b53b",
        "51f2d5d8-ea4d-4064-8892-82951750031e",
        "e68182ea-4237-4383-967f-90c1e3370bc7",
        "fb282519-d103-4dd3-bc12-cb271d631dfc",
    ];
    let extra: Vec<String> = extra_keys
        .iter()
        .enumerate()
        .map(|(index, key)| {
            let ident = format!("{{1,0,{}}}", synthetic_uid(20 + index as u128));
            let inner = if index == 0 || index == 2 {
                format!("{{0,{ident}}}")
            } else {
                format!("{{{ident}}}")
            };
            format!("{{{key},{{1,{inner},0}}}}")
        })
        .collect();

    let root_body = format!(
        "{{2,{{{ROOT_UUID}}},7,{header},{section},{},{{{{1,\"\",\"\"}},{{1220031552}}}}}}",
        extra.join(",")
    );

    let mut rows: Vec<(String, String)> = vec![
        ("root".to_string(), format!("{{2,{ROOT_UUID},}}")),
        ("version".to_string(), "{{216,0,{1,0}}}".to_string()),
        (ROOT_UUID.to_string(), root_body),
        (CATALOG_UUID.to_string(), catalog),
    ];
    if matches!(mode, ScopeFixtureMode::WithTwoCatalogsOwningSameForm) {
        rows.push((
            SECOND_CATALOG_UUID.to_string(),
            build_catalog_row(
                SECOND_CATALOG_UUID,
                "OtherProducts",
                30,
                Some(COMMON_FORM_UUID),
            ),
        ));
    }
    if !matches!(mode, ScopeFixtureMode::CatalogOnly) {
        rows.push((COMMON_FORM_UUID.to_string(), form_declaration));
    }
    if matches!(
        mode,
        ScopeFixtureMode::WithCommonFormAndLayout
            | ScopeFixtureMode::WithTwoCatalogsOwningSameForm
            | ScopeFixtureMode::WithOrphanUnregisteredForm
    ) {
        rows.push((format!("{COMMON_FORM_UUID}.0"), layout));
    }

    let mut keys = vec![String::new()];
    keys.extend(rows.iter().map(|(key, _)| key.clone()));
    keys.push("versions".to_string());
    let version_pairs: Vec<String> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| format!("\"{key}\",{}", synthetic_uid(50 + index as u128)))
        .collect();
    rows.push((
        "versions".to_string(),
        format!("{{1,{},{}}}", keys.len(), version_pairs.join(",")),
    ));

    for (key, text) in rows {
        write_deflated_row(rows_dir, &key, &text);
    }
}

fn scope_dump_args(
    rows_dir: &Path,
    output_dir: &Path,
    objects: Vec<String>,
    file_names: Vec<String>,
) -> MssqlDumpConfigArgs {
    MssqlDumpConfigArgs {
        sqlcmd: None,
        bcp_executable: None,
        runtime_journal: None,
        server: "localhost".to_string(),
        sql_user: None,
        sql_pwd: None,
        sql_pwd_env: "IBCMD_DB_PSW".to_string(),
        trust_server_certificate: false,
        database: String::new(),
        rows_dir: Some(rows_dir.to_path_buf()),
        file_infobase: None,
        postgres: None,
        postgres_snapshot: None,
        model_export: false,
        output_dir: output_dir.to_path_buf(),
        overwrite: false,
        include_config_save: false,
        main_configuration: false,
        file_names,
        file_name_lists: Vec::new(),
        objects,
        inflate: false,
        extract_module_text: true,
        extract_metadata_xml: true,
        chart_series_names: MoxelChartSeriesAutomaticName::Stored,
        require_complete_root_metadata: false,
        require_complete_source_assets: false,
        collect_all_source_asset_diagnostics: false,
        platform: None,
        source_version: InfobaseConfigSourceVersion::V2_21,
        no_binary_rows: true,
        write_binary_rows: false,
        write_manifest: false,
        base: None,
        sync: false,
    }
}

fn select_catalog_products(
    _table: &ConfigTable<'_>,
    objects: &[String],
    _recursion: Option<bool>,
) -> anyhow::Result<BTreeSet<String>> {
    let mut selected = BTreeSet::new();
    for object in objects {
        match object.as_str() {
            "Catalog.Products" => {
                selected.insert(CATALOG_UUID.to_string());
            }
            "Catalog.Products+ConflictingForm" => {
                selected.insert(CATALOG_UUID.to_string());
                selected.insert(COMMON_FORM_UUID.to_string());
                selected.insert(format!("{COMMON_FORM_UUID}.0"));
            }
            "CommonForm.Panel" => {
                selected.insert(COMMON_FORM_UUID.to_string());
                selected.insert(format!("{COMMON_FORM_UUID}.0"));
            }
            other => anyhow::bail!("unexpected object selector {other}"),
        }
    }
    Ok(selected)
}

static OFFLINE_ROWS_TEST_LOCK: Mutex<()> = Mutex::new(());

fn run_scope_dump(
    args: &MssqlDumpConfigArgs,
    hooks: DumpHooks,
) -> anyhow::Result<ibcmd_dump::mssql_dump::MssqlDumpConfigReport> {
    let _guard = OFFLINE_ROWS_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    dump_config_with(args, hooks)
}

#[test]
fn mssql_dump_selected_catalog_ignores_unrelated_common_form() {
    let mut products_xmls = Vec::new();
    for (label, mode) in [
        ("mode-0-catalog-only", ScopeFixtureMode::CatalogOnly),
        (
            "mode-1-common-form-decl",
            ScopeFixtureMode::WithCommonFormDeclarationOnly,
        ),
        (
            "mode-2-common-form-layout",
            ScopeFixtureMode::WithCommonFormAndLayout,
        ),
    ] {
        let temp = TempDirectory::new(label);
        let rows_dir = temp.path().join("rows");
        let out_dir = temp.path().join("out");
        build_scope_rows_dir(&rows_dir, mode);

        let args = scope_dump_args(
            &rows_dir,
            &out_dir,
            vec!["Catalog.Products".to_string()],
            Vec::new(),
        );
        let report = run_scope_dump(
            &args,
            DumpHooks {
                select_objects: Some(select_catalog_products),
                ..DumpHooks::default()
            },
        )
        .unwrap();
        let table = &report.tables[0];
        assert_eq!(
            table.metadata_root_inventory.emitted, 1,
            "{label}: expected 1 emitted metadata descriptor"
        );
        assert_eq!(
            table.source_assets.status,
            SourceAssetCompletenessStatus::Complete,
            "{label}: unrelated CommonForm must not downgrade status; report: {:?}",
            table.source_assets
        );
        assert!(
            table.source_assets.candidate_set_complete,
            "{label}: candidate_set_complete must stay true"
        );
        assert!(
            table.source_assets.reasons.is_empty(),
            "{label}: unexpected reasons: {:?}",
            table.source_assets.reasons
        );
        assert!(
            table.source_assets.affected_assets.is_empty(),
            "{label}: unexpected affected assets: {:?}",
            table.source_assets.affected_assets
        );

        let xml = fs::read_to_string(out_dir.join("Catalogs/Products.xml")).unwrap();
        assert!(xml.contains("<Name>Products</Name>"));
        products_xmls.push(xml);
    }

    assert_eq!(products_xmls[0], products_xmls[1]);
    assert_eq!(products_xmls[0], products_xmls[2]);

    // Also verify `--file-name <catalog_uuid>` scoped selection stays Complete.
    let temp = TempDirectory::new("file-name-scope");
    let rows_dir = temp.path().join("rows");
    let out_dir = temp.path().join("out");
    build_scope_rows_dir(&rows_dir, ScopeFixtureMode::WithCommonFormAndLayout);
    let args = scope_dump_args(
        &rows_dir,
        &out_dir,
        Vec::new(),
        vec![CATALOG_UUID.to_string()],
    );
    let report = run_scope_dump(&args, DumpHooks::default()).unwrap();
    let table = &report.tables[0];
    assert_eq!(
        table.source_assets.status,
        SourceAssetCompletenessStatus::Complete
    );
    assert!(table.source_assets.candidate_set_complete);
    assert!(table.source_assets.reasons.is_empty());
}

#[test]
fn mssql_dump_common_form_succeeds_and_conflicting_owned_form_still_reports_uncertainty() {
    // Selecting CommonForm.Panel directly exports Panel.xml + Form.xml cleanly.
    {
        let temp = TempDirectory::new("select-common-form");
        let rows_dir = temp.path().join("rows");
        let out_dir = temp.path().join("out");
        build_scope_rows_dir(&rows_dir, ScopeFixtureMode::WithCommonFormAndLayout);
        let args = scope_dump_args(
            &rows_dir,
            &out_dir,
            vec!["CommonForm.Panel".to_string()],
            Vec::new(),
        );
        let report = run_scope_dump(
            &args,
            DumpHooks {
                select_objects: Some(select_catalog_products),
                ..DumpHooks::default()
            },
        )
        .unwrap();
        let table = &report.tables[0];
        assert_eq!(
            table.source_assets.status,
            SourceAssetCompletenessStatus::Complete,
            "unowned CommonForm.Panel should be complete: {:?}",
            table.source_assets
        );
        assert!(table.source_assets.candidate_set_complete);
        assert!(table.source_assets.reasons.is_empty());
        assert!(out_dir.join("CommonForms/Panel.xml").exists());
        assert!(out_dir.join("CommonForms/Panel/Ext/Form.xml").exists());
    }

    // Full dump with CommonForm.Panel also strips the unowned CommonForm false positive.
    {
        let temp = TempDirectory::new("full-dump-common-form");
        let rows_dir = temp.path().join("rows");
        let out_dir = temp.path().join("out");
        build_scope_rows_dir(&rows_dir, ScopeFixtureMode::WithCommonFormAndLayout);
        let args = scope_dump_args(&rows_dir, &out_dir, Vec::new(), Vec::new());
        let report = run_scope_dump(&args, DumpHooks::default()).unwrap();
        assert!(out_dir.join("Configuration.xml").is_file());
        let table = &report.tables[0];
        assert!(
            !table
                .source_assets
                .reasons
                .contains_key("source_asset.form_owner_resolution.uncertain"),
            "full dump with valid CommonForm.Panel must not emit form_owner_resolution.uncertain: {:?}",
            table.source_assets
        );
        assert!(
            !table
                .source_assets
                .affected_assets
                .iter()
                .any(|asset| asset.source_row_id == format!("{COMMON_FORM_UUID}.0")),
            "full dump must not flag CommonForm.Panel layout row: {:?}",
            table.source_assets.affected_assets
        );
        assert!(out_dir.join("Catalogs/Products.xml").exists());
        assert!(out_dir.join("CommonForms/Panel.xml").exists());
        assert!(out_dir.join("CommonForms/Panel/Ext/Form.xml").exists());
    }

    // Negative cases:
    // 1. Two catalogs both claim ownership of the same form -> selecting Catalog.Products
    //    (with its owned form) must still report form_owner_resolution.uncertain.
    // 2. An orphan form NOT registered as a CommonForm -> selecting it must still report
    //    form_owner_resolution.uncertain.
    for (label, mode, selector) in [
        (
            "ambiguous-two-catalog-owners",
            ScopeFixtureMode::WithTwoCatalogsOwningSameForm,
            "Catalog.Products+ConflictingForm",
        ),
        (
            "orphan-unregistered-form",
            ScopeFixtureMode::WithOrphanUnregisteredForm,
            "CommonForm.Panel",
        ),
    ] {
        let temp = TempDirectory::new(label);
        let rows_dir = temp.path().join("rows");
        let out_dir = temp.path().join("out");
        build_scope_rows_dir(&rows_dir, mode);
        let args = scope_dump_args(&rows_dir, &out_dir, vec![selector.to_string()], Vec::new());
        let report = run_scope_dump(
            &args,
            DumpHooks {
                select_objects: Some(select_catalog_products),
                ..DumpHooks::default()
            },
        )
        .unwrap();
        let table = &report.tables[0];
        assert_eq!(
            table.source_assets.status,
            SourceAssetCompletenessStatus::Unknown,
            "{label}: uncertain form ownership must remain Unknown: {:?}",
            table.source_assets
        );
        assert!(!table.source_assets.candidate_set_complete, "{label}");
        assert!(
            table
                .source_assets
                .reasons
                .contains_key("source_asset.form_owner_resolution.uncertain"),
            "{label}: missing uncertainty reason: {:?}",
            table.source_assets.reasons
        );
        assert!(
            table
                .source_assets
                .affected_assets
                .iter()
                .any(|asset| asset.source_row_id == format!("{COMMON_FORM_UUID}.0")),
            "{label}: missing conflicting form row in affected_assets: {:?}",
            table.source_assets.affected_assets
        );
    }
}

#[test]
fn incremental_subsystem_keeps_the_unselected_owner_name() -> anyhow::Result<()> {
    use ibcmd_module_blob::{deflate_raw, inflate_raw};
    use ibcmd_restructure::brace::{Brace, parse_row, serialize_row};
    use ibcmd_xml::config_dump_info::ConfigDumpInfo;

    const OWNER: &str = "7b1d4f0e-2c3a-4e5f-9a1b-000000000101";
    const CHILD: &str = "7b1d4f0e-2c3a-4e5f-9a1b-000000000102";
    const CHILD_XML: &str = "Subsystems/Верх/Subsystems/Низ.xml";
    let temp = TempDirectory::new("incremental-subsystem");
    let rows = temp.path().join("rows");
    fs::create_dir(&rows)?;
    let bytes = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/external/nested_subsystems/input.cf"),
    )?;
    let archive = decode_packed_archive(
        Cursor::new(bytes),
        ResourceLimits::default(),
        StorageProfileId::parse("storage:cf-cli")?,
    )?;
    for entry in archive.entries() {
        fs::write(
            rows.join(format!("{}__part0.bin", entry.name())),
            entry.payload(),
        )?;
    }
    let full = temp.path().join("full");
    let mut args = scope_dump_args(&rows, &full, vec![], vec![]);
    run_scope_dump(&args, DumpHooks::default())?;
    let info = fs::read(full.join("ConfigDumpInfo.xml"))?;

    // A bad IncludeHelpInContents leaves the identity and child list intact.
    let path = rows.join(format!("{OWNER}__part0.bin"));
    let mut owner = parse_row(&inflate_raw(&fs::read(&path)?)?)?;
    owner.as_list_mut().unwrap()[1].as_list_mut().unwrap()[2] = Brace::num(99);
    fs::write(path, deflate_raw(&serialize_row(&owner))?)?;

    let base = temp.path().join("base.xml");
    args.base = Some(base.clone());
    for changed in [CHILD, OWNER] {
        let mut reference = ConfigDumpInfo::parse(&info)?;
        let entry = reference
            .entries
            .iter_mut()
            .find(|entry| entry.id == changed)
            .unwrap();
        let first = if entry.config_version.starts_with('0') {
            "1"
        } else {
            "0"
        };
        entry.config_version.replace_range(..1, first);
        fs::write(&base, reference.to_native_bytes()?)?;
        args.output_dir = temp.path().join(changed);
        let result = run_scope_dump(&args, DumpHooks::default());
        if changed == CHILD {
            let summary = result?.incremental.unwrap();
            assert_eq!(summary.mode, "incremental");
            assert_eq!(summary.changed_entries, 1);
            assert_eq!(
                fs::read(args.output_dir.join(CHILD_XML))?,
                fs::read(full.join(CHILD_XML))?
            );
        } else {
            let message = format!("{:#}", result.unwrap_err());
            assert!(
                message.contains(OWNER) && message.contains("expected 0/1, got 99"),
                "{message}"
            );
        }
        assert!(!args.output_dir.join("Subsystems/Верх.xml").exists());
    }
    Ok(())
}
