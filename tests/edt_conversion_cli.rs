#[path = "../crates/ibcmd-edt/tests/support/adopted_chart.rs"]
mod adopted_chart;

use ibcmd_edt::{ReaderLimits, read_project, read_xml_source};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("crates/ibcmd-edt/tests/fixtures/subsystem-ci/src")
}

struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ibcmd-edt-cli-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(input: &Path, output: &Path, from: &str, to: &str, extra: &[&str]) -> Output {
    let profile = |format| {
        if format == "xml" {
            "xml-2.21"
        } else {
            "edt-2025.2.3-xml-2.21"
        }
    };
    run_profiles(input, output, from, to, (profile(from), profile(to)), extra)
}

fn run_profiles(
    input: &Path,
    output: &Path,
    from: &str,
    to: &str,
    profiles: (&str, &str),
    extra: &[&str],
) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .arg("convert")
        .arg(input)
        .arg(output)
        .args([
            "--source-format",
            from,
            "--target-format",
            to,
            "--source-profile",
            profiles.0,
            "--target-profile",
            profiles.1,
        ])
        .args(extra)
        .env("PATH", "")
        .output()
        .unwrap()
}

fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn edt_conversion_is_offline_preflighted_and_exact_on_unchanged_return() {
    let temp = Temp::new("roundtrip");
    let project = temp.0.join("project");
    let preview = success(run(&fixture(), &project, "xml", "edt", &["--dry-run"]));
    assert_eq!(preview["ok"], true);
    assert_eq!(preview["output_published"], false);
    assert_eq!(preview["phases"][4]["status"], "completed");
    assert_eq!(preview["phases"][5]["status"], "skipped_dry_run");
    assert!(!project.exists());
    let published = success(run(&fixture(), &project, "xml", "edt", &[]));
    assert_eq!(published["output_published"], true);
    assert_eq!(published["publication"]["artifact"], "edt");
    assert!(published["edt"]["files"].as_array().unwrap().len() > 1);
    read_project(&project, ReaderLimits::default()).unwrap();
    let returned = temp.0.join("returned");
    let report = success(run(&project, &returned, "edt", "xml", &[]));
    assert_eq!(report["publication"]["artifact"], "xml");
    let source = read_xml_source(fixture(), ReaderLimits::default()).unwrap();
    assert_eq!(
        source,
        read_xml_source(&returned, ReaderLimits::default()).unwrap()
    );
    assert!(returned.join("ConfigDumpInfo.xml").is_file());
}

#[test]
fn edt_source_profile_detection_does_not_hide_unknown_namespace_cells() {
    for (label, namespaces) in [
        (
            "many-namespaces",
            (0..384)
                .map(|index| format!(" xmlns:source{index}=\"urn:ibcmd:source:{index}\""))
                .collect::<String>(),
        ),
        (
            "long-prefix",
            format!(" xmlns:{}=\"urn:ibcmd:source\"", "p".repeat(1_025)),
        ),
    ] {
        let temp = Temp::new(label);
        let source = temp.0.join("source");
        let fixture = read_xml_source(fixture(), ReaderLimits::default()).unwrap();
        for entry in fixture.entries() {
            let path = source.join(entry.path().as_str());
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, entry.bytes()).unwrap();
        }
        let descriptor = source.join("Configuration.xml");
        let original = fs::read_to_string(&descriptor).unwrap();
        assert!(original.contains("<MetaDataObject "));
        fs::write(
            &descriptor,
            original.replacen(
                "<MetaDataObject ",
                &format!("<MetaDataObject{namespaces} "),
                1,
            ),
        )
        .unwrap();
        let project = temp.0.join("project");
        let rejected = run(&source, &project, "xml", "edt", &["--dry-run"]);
        assert!(!rejected.status.success());
        let report: Value = serde_json::from_slice(&rejected.stderr).unwrap();
        assert_eq!(report["phases"][0]["status"], "completed");
        assert_eq!(
            report["errors"][0]["code"],
            "conversion.edt-encode-preflight-failed"
        );
        assert!(
            report["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("source cell(s) not covered")
        );
        assert_eq!(report["output_published"], false);
        assert!(!project.exists());
    }
}

#[test]
fn edt_directory_conversion_accepts_a_standard_descriptor_above_65536_elements() {
    let temp = Temp::new("large-enum");
    let source = temp.0.join("source");
    let fixture = read_xml_source(fixture(), ReaderLimits::default()).unwrap();
    for entry in fixture.entries() {
        let path = source.join(entry.path().as_str());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, entry.bytes()).unwrap();
    }
    let configuration = source.join("Configuration.xml");
    let original = fs::read_to_string(&configuration).unwrap();
    fs::write(
        &configuration,
        original.replacen(
            "</ChildObjects>",
            "<Enum>LargeValues</Enum></ChildObjects>",
            1,
        ),
    )
    .unwrap();
    let root_start = original.find("<MetaDataObject ").unwrap();
    let root_end = root_start + original[root_start..].find('>').unwrap() + 1;
    let mut descriptor = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    descriptor.push_str(&original[root_start..root_end]);
    descriptor.push_str("<Enum uuid=\"40000000-0000-4000-8000-000000000000\"><Properties><Name>LargeValues</Name><Synonym/><Comment/></Properties><ChildObjects>");
    for index in 0..11_000 {
        descriptor.push_str(&format!("<EnumValue uuid=\"50000000-0000-4000-8000-{index:012x}\"><Properties><Name>Value{index}</Name><Synonym/><Comment/></Properties></EnumValue>"));
    }
    descriptor.push_str("</ChildObjects></Enum></MetaDataObject>");
    assert!(11_000 * 6 > 65_536);
    fs::create_dir(source.join("Enums")).unwrap();
    fs::write(source.join("Enums/LargeValues.xml"), descriptor).unwrap();
    let project = temp.0.join("project");
    let preview = success(run(&source, &project, "xml", "edt", &["--dry-run"]));
    assert_eq!(preview["output_published"], false);
    assert!(!project.exists());
    success(run(&source, &project, "xml", "edt", &[]));
    let returned = temp.0.join("returned");
    success(run(&project, &returned, "edt", "xml", &[]));
    for path in fixture
        .entries()
        .iter()
        .map(|entry| entry.path().as_str())
        .chain(["Enums/LargeValues.xml"])
    {
        assert_eq!(
            fs::read(source.join(path)).unwrap(),
            fs::read(returned.join(path)).unwrap(),
            "{path}"
        );
    }
}

#[test]
fn edt_input_and_output_report_paths_cannot_mutate_artifacts() {
    let temp = Temp::new("report-paths");
    let project = temp.0.join("project");
    success(run(&fixture(), &project, "xml", "edt", &[]));
    let output = temp.0.join("xml");
    let report_path = project.join("src/report.json");
    let failed = run(
        &project,
        &output,
        "edt",
        "xml",
        &["--report", report_path.to_str().unwrap()],
    );
    assert!(!failed.status.success());
    assert!(!output.exists());
    assert!(!report_path.exists());
    let report: Value = serde_json::from_slice(&failed.stderr).unwrap();
    assert_eq!(
        report["errors"][0]["code"],
        "conversion.report-path-conflict"
    );
    let nested = project.join("converted");
    assert!(!run(&project, &nested, "edt", "xml", &[]).status.success());
    assert!(!nested.exists());
    assert!(
        !run(&fixture(), &project, "xml", "edt", &[])
            .status
            .success()
    );
}

#[test]
fn edt_profile_is_not_an_xml_profile_and_unknown_migration_fails_closed() {
    let temp = Temp::new("profiles");
    let output = temp.0.join("project");
    let mismatched = run_profiles(
        &fixture(),
        &output,
        "xml",
        "edt",
        ("edt-2025.2.3-xml-2.21", "edt-2025.2.3-xml-2.21"),
        &[],
    );
    assert!(!mismatched.status.success());
    let report: Value = serde_json::from_slice(&mismatched.stderr).unwrap();
    assert_eq!(
        report["errors"][0]["code"],
        "conversion.profile-format-mismatch"
    );
    assert!(!output.exists());
    let downgraded = run_profiles(
        &fixture(),
        &output,
        "xml",
        "edt",
        ("xml-2.21", "edt-2025.2.3-xml-2.20"),
        &[],
    );
    assert!(!downgraded.status.success());
    let report: Value = serde_json::from_slice(&downgraded.stderr).unwrap();
    assert_eq!(
        report["errors"][0]["code"],
        "conversion.edt-migration-unsupported"
    );
    assert!(!output.exists());
}

#[test]
fn edt_xml_profile_checks_descriptors_and_accepts_unversioned_interface_bodies() {
    let temp = Temp::new("descriptor-profile");
    let source = temp.0.join("source");
    let fixture = read_xml_source(fixture(), ReaderLimits::default()).unwrap();
    for entry in fixture.entries() {
        let path = source.join(entry.path().as_str());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, entry.bytes()).unwrap();
    }
    let mut interface = String::from("\u{feff}");
    interface.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<ClientApplicationInterface xmlns=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"InterfaceLayouter\">\r\n",
    );
    // Platform-defined panel identities are fixture data; the CLI does not
    // expose or depend directly on the adapter's private intermediate model.
    for id in [
        "b553047f-c9aa-4157-978d-448ecad24248",
        "13322b22-3960-4d68-93a6-fe2dd7f28ca3",
        "c933ac92-92cd-459d-81cc-e0c8a83ced99",
        "cbab57f2-a0f3-4f0a-89ea-4cb19570ab75",
        "b2735bd3-d822-4430-ba59-c9e869693b24",
        "8e10648b-f52d-4ec2-b4dd-87de33778d95",
    ] {
        interface.push_str(&format!("\t<panelDef id=\"{id}\"/>\r\n"));
    }
    interface.push_str("</ClientApplicationInterface>");
    let body = source.join("Ext/ClientApplicationInterface.xml");
    fs::create_dir_all(body.parent().unwrap()).unwrap();
    fs::write(&body, &interface).unwrap();
    let output = temp.0.join("project");
    let report = success(run(&source, &output, "xml", "edt", &["--dry-run"]));
    assert_eq!(report["output_published"], false);
    assert!(!output.exists());

    // A real subordinate descriptor still has to match the selected profile.
    // Its physical folder can classify it as a form or template instead of
    // MetadataXml, which must not bypass the descriptor gate.
    let descriptor_path = source.join("Catalogs/Parent/Forms/ProfileMismatch.xml");
    fs::create_dir_all(descriptor_path.parent().unwrap()).unwrap();
    fs::write(
        &descriptor_path,
        "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"2.20\"><Form uuid=\"11111111-1111-4111-8111-111111111111\"><Properties><Name>ProfileMismatch</Name></Properties></Form></MetaDataObject>",
    )
    .unwrap();
    let failed = run(&source, &output, "xml", "edt", &["--dry-run"]);
    assert!(!failed.status.success());
    let report: Value = serde_json::from_slice(&failed.stderr).unwrap();
    assert_eq!(
        report["errors"][0]["code"],
        "conversion.xml-source-profile-mismatch"
    );
    assert_eq!(
        report["errors"][0]["path"],
        "Catalogs/Parent/Forms/ProfileMismatch.xml"
    );
    assert!(!output.exists());
    assert_eq!(fs::read_to_string(body).unwrap(), interface);
}

fn xml_220_fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/empty-xml-8.3.27")
}

/// The exact 2026.2.2 project profile is the only way to reach the EDT tool
/// model: the XML 2.20 tree goes to EDT and back without a single changed
/// configuration byte, and every report names the independent axes.
#[test]
fn edt_2026_2_2_profile_round_trip_restores_xml_220_unchanged() {
    let temp = Temp::new("edt-2026-2-2");
    let source = xml_220_fixture();
    let project = temp.0.join("project");
    let to_edt = success(run_profiles(
        &source,
        &project,
        "xml",
        "edt",
        ("xml-2.20", "edt-2026.2.2-xml-2.20"),
        &[],
    ));
    assert_eq!(to_edt["output_published"], true);
    assert_eq!(to_edt["publication"]["artifact"], "edt");
    assert_eq!(to_edt["edt"]["edt_version"], "2026.2.2");
    assert_eq!(to_edt["edt"]["xml_dialect"], "2.20");
    assert_eq!(to_edt["edt"]["runtime_version"], "8.3.27");
    read_project(&project, ReaderLimits::default()).unwrap();

    let returned = temp.0.join("returned");
    let to_xml = success(run_profiles(
        &project,
        &returned,
        "edt",
        "xml",
        ("edt-2026.2.2-xml-2.20", "xml-2.20"),
        &[],
    ));
    assert_eq!(to_xml["output_published"], true);
    assert_eq!(to_xml["publication"]["artifact"], "xml");
    assert_eq!(to_xml["edt"]["edt_version"], "2026.2.2");
    assert_eq!(to_xml["edt"]["xml_dialect"], "2.20");
    assert_eq!(to_xml["edt"]["runtime_version"], "8.3.27");
    assert!(returned.join("ConfigDumpInfo.xml").is_file());
    assert_eq!(
        read_xml_source(&source, ReaderLimits::default()).unwrap(),
        read_xml_source(&returned, ReaderLimits::default()).unwrap()
    );
}

/// An unknown EDT profile fails closed, and the registry-derived hint the
/// direct EDT import resolver renders names the current profile. The import
/// input does not exist, which proves the refusal precedes reading it.
#[test]
fn edt_unknown_profile_fails_closed_and_lists_registry_profiles() {
    let temp = Temp::new("unknown-profile");
    let output = temp.0.join("project");
    let rejected = run_profiles(
        &xml_220_fixture(),
        &output,
        "xml",
        "edt",
        ("xml-2.20", "edt-2026.3.0-xml-2.20"),
        &[],
    );
    assert!(!rejected.status.success());
    let report: Value = serde_json::from_slice(&rejected.stderr).unwrap();
    assert_eq!(report["errors"][0]["code"], "conversion.profile-not-found");
    assert_eq!(report["output_published"], false);
    assert!(!output.exists());

    let imports = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["infobase", "config", "import"])
        .arg(temp.0.join("absent-edt-project"))
        .args([
            "--source-format=edt",
            "--source-profile=edt-2026.3.0-xml-2.20",
        ])
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(!imports.status.success());
    let diagnostic = String::from_utf8_lossy(&imports.stderr);
    assert!(
        diagnostic.contains("edt-2025.1-xml-2.20"),
        "registry listing is missing 2025.1 series profile: {diagnostic}"
    );
    assert!(
        diagnostic.contains("edt-2025.2-xml-2.20"),
        "registry listing is missing 2025.2 series profile: {diagnostic}"
    );
    assert!(
        diagnostic.contains("edt-2026.1-xml-2.20"),
        "registry listing is missing 2026.1 series profile: {diagnostic}"
    );
    assert!(
        diagnostic.contains("edt-2026.2-xml-2.20"),
        "registry listing is missing 2026.2 series profile: {diagnostic}"
    );
    assert!(
        diagnostic.contains("edt-2025.2.3-xml-2.20"),
        "registry listing is missing legacy profile: {diagnostic}"
    );
    assert!(
        diagnostic.contains("edt-2026.2.2-xml-2.20"),
        "registry listing is missing legacy 2026.2.2 profile: {diagnostic}"
    );
}

/// Exact admission has no version-range, prefix or `latest` fallback on either
/// profile endpoint.
#[test]
fn edt_version_ranges_and_latest_are_not_resolved() {
    let temp = Temp::new("version-fallbacks");
    let source = xml_220_fixture();
    for (index, profile) in ["latest", "edt-2026.2.x-xml-2.20", "edt-2024.2-xml-2.20"]
        .iter()
        .enumerate()
    {
        let output = temp.0.join(format!("output-{index}"));
        let rejected = run_profiles(&source, &output, "xml", "edt", ("xml-2.20", profile), &[]);
        assert!(
            !rejected.status.success(),
            "target profile {profile} was resolved"
        );
        let report: Value = serde_json::from_slice(&rejected.stderr).unwrap();
        assert_eq!(report["errors"][0]["code"], "conversion.profile-not-found");
        assert!(!output.exists());
    }
    let output = temp.0.join("output-source");
    let rejected = run_profiles(
        &temp.0.join("absent-edt-project"),
        &output,
        "edt",
        "xml",
        ("latest", "xml-2.20"),
        &[],
    );
    assert!(
        !rejected.status.success(),
        "source profile latest was resolved"
    );
    let report: Value = serde_json::from_slice(&rejected.stderr).unwrap();
    assert_eq!(report["errors"][0]["code"], "conversion.profile-not-found");
    assert!(!output.exists());
}

/// An external `--profile-dir` profile is subject to the same evidence gate as
/// the bundled ones, before any output is published.
#[test]
fn edt_external_evidence_free_profile_is_refused_before_publication() {
    let temp = Temp::new("evidence-free");
    let profiles = temp.0.join("profiles");
    fs::create_dir(&profiles).unwrap();
    fs::write(
        profiles.join("edt-2026.2.2-xml-2.20-x.json"),
        r#"{"schema_version":1,"id":"edt-2026.2.2-xml-2.20-x","status":"experimental","xml_dialect":"2.20","constants":{"edt.project-format":"mdo","edt.tool-version":"2026.2.2","edt.runtime-version":"8.3.27"},"evidence":[]}"#,
    )
    .unwrap();
    let output = temp.0.join("project");
    let rejected = run_profiles(
        &xml_220_fixture(),
        &output,
        "xml",
        "edt",
        ("xml-2.20", "edt-2026.2.2-xml-2.20-x"),
        &["--profile-dir", profiles.to_str().unwrap()],
    );
    assert!(!rejected.status.success());
    let report: Value = serde_json::from_slice(&rejected.stderr).unwrap();
    assert_eq!(
        report["errors"][0]["code"],
        "conversion.edt-profile-evidence-missing"
    );
    assert!(
        report["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("edt-profile-evidence-missing")
    );
    assert_eq!(report["output_published"], false);
    assert!(!output.exists());
}

/// An external `--profile-dir` profile is validated through the typed EDT axes:
/// a malformed, missing or unwitnessed axis is refused before any input is read.
#[test]
fn edt_external_bad_edt_axis_is_refused_before_input() {
    let temp = Temp::new("bad-axis");
    for (index, (id, constants, expected_code)) in [
        (
            "edt-2026.9.1-xml-2.20-x",
            r#"{"edt.project-format":"mdo","edt.tool-version":"2026.9.1","edt.runtime-version":"8.3.27"}"#,
            "conversion.edt-tool-version-not-witnessed",
        ),
        (
            "edt-latest-tool-xml-2.20-x",
            r#"{"edt.project-format":"mdo","edt.tool-version":"latest","edt.runtime-version":"8.3.27"}"#,
            "conversion.edt-profile-tool-version-invalid",
        ),
        (
            "edt-bad-project-format-xml-2.20-x",
            r#"{"edt.project-format":"xml","edt.tool-version":"2026.2.2","edt.runtime-version":"8.3.27"}"#,
            "conversion.edt-profile-project-format-unsupported",
        ),
        (
            "edt-missing-project-format-xml-2.20-x",
            r#"{"edt.tool-version":"2026.2.2","edt.runtime-version":"8.3.27"}"#,
            "conversion.edt-profile-project-format-missing",
        ),
        (
            "edt-bad-runtime-xml-2.20-x",
            r#"{"edt.project-format":"mdo","edt.tool-version":"2026.2.2","edt.runtime-version":"8.3"}"#,
            "conversion.edt-profile-runtime-version-invalid",
        ),
        (
            "edt-missing-runtime-xml-2.20-x",
            r#"{"edt.project-format":"mdo","edt.tool-version":"2026.2.2"}"#,
            "conversion.edt-profile-runtime-version-missing",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let profiles = temp.0.join(format!("profiles-{index}"));
        fs::create_dir(&profiles).unwrap();
        fs::write(
            profiles.join(format!("{id}.json")),
            format!(
                r#"{{"schema_version":1,"id":"{id}","status":"experimental","xml_dialect":"2.20","constants":{constants},"evidence":["docs/edt/current-model-inventory.md"]}}"#
            ),
        )
        .unwrap();
        let output = temp.0.join(format!("project-{index}"));
        let rejected = run_profiles(
            &temp.0.join("absent-edt-project"),
            &output,
            "edt",
            "xml",
            (id, "xml-2.20"),
            &["--profile-dir", profiles.to_str().unwrap()],
        );
        assert!(
            !rejected.status.success(),
            "external profile `{id}` was accepted"
        );
        let report: Value = serde_json::from_slice(&rejected.stderr).unwrap();
        assert_eq!(report["errors"][0]["code"], expected_code, "profile `{id}`");
        assert_eq!(report["output_published"], false);
        assert!(!output.exists());
    }
}

/// EDT to CF has no verified direct adapter; the refusal names only the
/// supported XML route and publishes nothing.
#[test]
fn edt_to_cf_direct_route_is_unsupported() {
    let temp = Temp::new("edt-cf-route");
    for (from, to, profiles) in [
        (
            "edt",
            "cf",
            ("edt-2026.2.2-xml-2.20", "platform-8.3.27.1989"),
        ),
        (
            "cf",
            "edt",
            ("platform-8.3.27.1989", "edt-2026.2.2-xml-2.20"),
        ),
    ] {
        let output = temp.0.join(format!("{from}-{to}"));
        let rejected = run_profiles(
            &temp.0.join("absent-input"),
            &output,
            from,
            to,
            profiles,
            &[],
        );
        assert!(!rejected.status.success());
        let report: Value = serde_json::from_slice(&rejected.stderr).unwrap();
        assert_eq!(report["errors"][0]["code"], "conversion.route-unsupported");
        assert!(!output.exists());
    }
}

fn catalog_project(project: &Path, runtime: &str) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/tools/coverage/trial_inputs/reports/Catalog");
    for relative in [
        ".project",
        "src/Configuration/Configuration.mdo",
        "src/Catalogs/CovTemplate/CovTemplate.mdo",
    ] {
        let target = project.join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(fixture.join(relative), target).unwrap();
    }
    fs::create_dir(project.join("DT-INF")).unwrap();
    fs::write(
        project.join("DT-INF/PROJECT.PMF"),
        format!("Manifest-Version: 1.0\r\nRuntime-Version: {runtime}\r\n"),
    )
    .unwrap();
}

#[test]
fn adopted_chart_manager_with_lf_survives_extension_bootstrap() {
    let temp = Temp::new("chart-manager");
    let project = temp.0.join("project");
    let xml = temp.0.join("xml");
    let cfe = temp.0.join("chart.cfe");
    let back = temp.0.join("back");
    let chart = "ChartsOfCharacteristicTypes/InheritedChart";
    let input = adopted_chart::adopted_chart_input(
        "<managerModule>Extended</managerModule>",
        Some("// Probe\n"),
    );
    ibcmd_xml::source_tree::publish_new_with_limits(
        input.tree(),
        &project,
        ReaderLimits::default(),
    )
    .unwrap();
    success(run_profiles(
        &project,
        &xml,
        "edt",
        "xml",
        ("edt-2025.2-xml-2.20", "xml-2.20"),
        &[],
    ));
    for (verb, input, output) in [("bootstrap", &xml, &cfe), ("export", &cfe, &back)] {
        success(
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(["cf", verb])
                .arg(input)
                .arg(output)
                .args(["--platform", "8.3.27.2214"])
                .env("PATH", "")
                .output()
                .unwrap(),
        );
    }
    let module = format!("{chart}/Ext/ManagerModule.bsl");
    assert_eq!(
        fs::read(xml.join(&module)).unwrap(),
        b"\xef\xbb\xbf// Probe\n"
    );
    assert_eq!(
        fs::read(back.join(&module)).unwrap(),
        b"\xef\xbb\xbf// Probe\r\n"
    );
    let returned = fs::read_to_string(back.join(format!("{chart}.xml"))).unwrap();
    assert!(returned.contains("uuid=\"ee000000-0000-4000-8000-000000000101\""));
    assert!(returned.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(returned.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000101</ExtendedConfigurationObject>"));
    assert!(returned.contains("<xr:Property>ManagerModule</xr:Property>"));
    assert!(returned.contains("<xr:State>Extended</xr:State>"));
}

#[test]
fn edt_compatibility_8327_on_85_preserves_the_window_mode_through_cf() {
    let temp = Temp::new("window-mode");
    let project = temp.0.join("project");
    catalog_project(&project, "8.5.1");
    let xml = temp.0.join("xml");
    success(run(&project, &xml, "edt", "xml", &[]));
    let cf = temp.0.join("result.cf");
    let back = temp.0.join("back");
    for (verb, input, output) in [("bootstrap", &xml, &cf), ("export", &cf, &back)] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        command.args(["cf", verb]);
        if verb == "bootstrap" {
            command.arg("--base-free");
        }
        success(
            command
                .arg(input)
                .arg(output)
                .args(["--platform", "8.5.1"])
                .env("PATH", "")
                .output()
                .unwrap(),
        );
    }
    let expected = fs::read_to_string(xml.join("Configuration.xml")).unwrap();
    assert!(expected.contains("<CompatibilityMode>Version8_3_27</CompatibilityMode>"));
    assert!(expected.contains("<ClientApplicationWindowsOpenVariant>OpenDataInDialogs</ClientApplicationWindowsOpenVariant>"));
    assert!(
        expected
            .contains("<Version85InterfaceMigrationMode>DontUse</Version85InterfaceMigrationMode>")
    );
    // Ordinary XML reports the reader edition for extensions, independently
    // of the configuration mode (see docs/bootstrap-package-intent.md).
    let authored = "<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>";
    assert!(expected.contains(authored));
    assert_eq!(
        fs::read_to_string(back.join("Configuration.xml")).unwrap(),
        expected.replace(authored, &authored.replace("Version8_3_27", "Version8_5_1"))
    );
}

#[test]
fn edt_window_defaults_respect_explicit_properties_and_target_dialect() {
    let temp = Temp::new("window-controls");
    let project = temp.0.join("project");
    catalog_project(&project, "8.5.1");
    let path = project.join("src/Configuration/Configuration.mdo");
    let source = fs::read_to_string(&path).unwrap();
    for (case, compatibility, extra, windows, migration) in [
        (
            "tabs",
            "8.3.27",
            "<clientApplicationWindowsOpenVariant>OpenDataInTabs</clientApplicationWindowsOpenVariant>",
            "OpenDataInTabs",
            "DontUse",
        ),
        (
            "dialogs",
            "8.3.27",
            "<clientApplicationWindowsOpenVariant>OpenDataInDialogs</clientApplicationWindowsOpenVariant>",
            "OpenDataInDialogs",
            "DontUse",
        ),
        (
            "explicit-default",
            "8.3.27",
            "<version85InterfaceMigrationMode>DontUse</version85InterfaceMigrationMode>",
            "OpenDataInTabs",
            "DontUse",
        ),
        (
            "migration",
            "8.3.27",
            "<version85InterfaceMigrationMode>Use</version85InterfaceMigrationMode>",
            "OpenDataInTabs",
            "Use",
        ),
        ("current", "8.5.1", "", "OpenDataInTabs", "DontUse"),
    ] {
        let xml = temp.0.join(case);
        fs::write(
            &path,
            source.replace(
                "<compatibilityMode>8.3.27",
                &format!("{extra}<compatibilityMode>{compatibility}"),
            ),
        )
        .unwrap();
        success(run(&project, &xml, "edt", "xml", &[]));
        let config = fs::read_to_string(xml.join("Configuration.xml")).unwrap();
        assert!(config.contains(&format!("<ClientApplicationWindowsOpenVariant>{windows}</ClientApplicationWindowsOpenVariant>")), "{case}");
        assert!(
            config.contains(&format!(
                "<Version85InterfaceMigrationMode>{migration}</Version85InterfaceMigrationMode>"
            )),
            "{case}"
        );
    }
    let refused = temp.0.join("tabs.cf");
    let attempt = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap", "--base-free", "--platform", "8.5.1"])
        .arg(temp.0.join("tabs"))
        .arg(&refused)
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(!attempt.status.success());
    assert!(!refused.exists());
    let diagnostic = [attempt.stdout, attempt.stderr].concat();
    assert!(
        String::from_utf8_lossy(&diagnostic)
            .contains("Configuration 8.5 property cannot be retained")
    );
    let xml = temp.0.join("xml-27");
    catalog_project(&temp.0.join("project-27"), "8.3.27");
    success(run_profiles(
        &temp.0.join("project-27"),
        &xml,
        "edt",
        "xml",
        ("edt-2025.2-xml-2.20", "xml-2.20"),
        &[],
    ));
    let config = fs::read_to_string(xml.join("Configuration.xml")).unwrap();
    assert!(!config.contains("ClientApplicationWindowsOpenVariant"));
    assert!(!config.contains("Version85InterfaceMigrationMode"));
}
#[test]
fn edt_root_command_interface_reports_byte_shape_without_publishing() {
    let temp = Temp::new("root-cmi");
    let input = temp.0.join("edt");
    catalog_project(&input, "8.3.27");
    let path = "src/Configuration/CommandInterface.cmi";
    let interface = |first: &str, second: &str| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<cmi:CommandInterface xmlns:cmi="http://g5.1c.ru/v8/dt/cmi">
  <commandsVisibility>
    <visibilityFragments>
      <command>Catalog.CovTemplate.StandardCommand.OpenList</command>
      <visible/>
    </visibilityFragments>
  </commandsVisibility>
  <commandsOrder>
    <orderFragments>
      <group>NavigationPanelOrdinary</group>
      <commands>Catalog.CovTemplate.StandardCommand.{first}</commands>
      <commands>Catalog.CovTemplate.StandardCommand.{second}</commands>
    </orderFragments>
  </commandsOrder>
</cmi:CommandInterface>
"#
        )
        .replace('\n', "\r\n")
    };
    let profiles = ("edt-2025.2-xml-2.20", "xml-2.20");
    let cmi = interface("OpenList", "Create");
    for (index, body) in [&cmi, &interface("Create", "OpenList")]
        .into_iter()
        .enumerate()
    {
        fs::write(input.join(path), body).unwrap();
        let xml = temp.0.join(format!("xml{index}"));
        let back = temp.0.join(format!("back{index}"));
        success(run_profiles(&input, &xml, "edt", "xml", profiles, &[]));
        let result = fs::read_to_string(xml.join("Ext/CommandInterface.xml")).unwrap();
        let visibility = result
            .split_once("<CommandsVisibility>")
            .unwrap()
            .1
            .split_once("</CommandsVisibility>")
            .unwrap()
            .0;
        assert!(
            visibility.contains("Catalog.CovTemplate.StandardCommand.OpenList")
                && visibility.contains("<xr:Common>false</xr:Common>")
        );
        let order = result
            .split_once("<CommandsOrder>")
            .unwrap()
            .1
            .split_once("</CommandsOrder>")
            .unwrap()
            .0;
        assert_eq!(
            order.find("StandardCommand.OpenList").unwrap()
                < order.find("StandardCommand.Create").unwrap(),
            index == 0
        );
        success(run_profiles(
            &xml,
            &back,
            "xml",
            "edt",
            (profiles.1, profiles.0),
            &[],
        ));
        assert_eq!(fs::read(back.join(path)).unwrap(), body.as_bytes());
    }
    // Pure LF in root CommandInterface.cmi is accepted (#1257) and produces identical Designer XML.
    {
        let lf_cmi = cmi.replace("\r\n", "\n");
        fs::write(input.join(path), &lf_cmi).unwrap();
        let xml_lf = temp.0.join("xml_lf");
        success(run_profiles(&input, &xml_lf, "edt", "xml", profiles, &[]));
        let from_crlf = fs::read(temp.0.join("xml0/Ext/CommandInterface.xml")).unwrap();
        let from_lf = fs::read(xml_lf.join("Ext/CommandInterface.xml")).unwrap();
        assert_eq!(from_lf, from_crlf);
    }
    let visibility = cmi.find("  <commandsVisibility>").unwrap();
    let order = cmi.find("  <commandsOrder>").unwrap();
    let end = cmi.find("</cmi:CommandInterface>").unwrap();
    let reordered = [
        &cmi[..visibility],
        &cmi[order..end],
        &cmi[visibility..order],
        &cmi[end..],
    ]
    .concat();
    let mixed_eol = cmi.replacen("\r\n", "\n", 1);
    for (body, detail) in [
        (mixed_eol, "byte offset 38 (input 0x0A, EDT writer 0x0D)"),
        (
            format!("\u{feff}{cmi}"),
            "byte offset 0 (input 0xEF, EDT writer 0x3C)",
        ),
        (
            cmi.replace("cmi:", "ci:").replace("xmlns:cmi", "xmlns:ci"),
            "byte offset 42 (input 0x69, EDT writer 0x6D)",
        ),
        (cmi.replace("dt/cmi", "dt/other"), "byte offset 95"),
        (reordered, "does not round-trip byte-exactly"),
        (
            cmi.replace("<visible/>", "<visible />"),
            "does not round-trip byte-exactly",
        ),
        (
            cmi.replace("commandsOrder", "unknownRegion"),
            "unmodelled region",
        ),
    ] {
        let target = temp.0.join("rejected");
        fs::write(input.join(path), &body).unwrap();
        let result = run_profiles(&input, &target, "edt", "xml", profiles, &[]);
        let message = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.status.code(), Some(2), "{message}");
        assert!(
            message.contains("CommandInterface.cmi") && message.contains(detail),
            "{message}"
        );
        assert_eq!(
            message.contains("byte offset"),
            detail.starts_with("byte offset"),
            "{message}"
        );
        assert!(!target.exists());
        assert_eq!(fs::read(input.join(path)).unwrap(), body.as_bytes());
    }
}

#[test]
fn edt_pure_lf_root_cmi_and_mobile_content_convert_cleanly() {
    let temp = Temp::new("root-lf-sidecars");
    let input = temp.0.join("edt");
    catalog_project(&input, "8.3.27");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("crates/ibcmd-edt/tests/fixtures/repro-sparse-cases");
    let cmi_lf = fs::read_to_string(fixtures.join("root-command-interface-lf.cmi"))
        .unwrap()
        .replace("\r\n", "\n");
    let scc_lf = fs::read_to_string(fixtures.join("mobile-application-content-lf.scc"))
        .unwrap()
        .replace("\r\n", "\n");
    assert!(!cmi_lf.contains('\r') && cmi_lf.contains('\n'));
    assert!(!scc_lf.contains('\r') && scc_lf.contains('\n'));

    fs::write(
        input.join("src/Configuration/CommandInterface.cmi"),
        &cmi_lf,
    )
    .unwrap();
    fs::write(
        input.join("src/Configuration/MobileApplicationContent.scc"),
        &scc_lf,
    )
    .unwrap();

    let profiles = ("edt-2025.2-xml-2.20", "xml-2.20");
    let xml = temp.0.join("xml");
    success(run_profiles(&input, &xml, "edt", "xml", profiles, &[]));

    let cmi_xml = fs::read_to_string(xml.join("Ext/CommandInterface.xml")).unwrap();
    assert!(cmi_xml.contains("Catalog.CovTemplate.StandardCommand.OpenList"));
    let scc_bin = fs::read_to_string(xml.join("Ext/StandaloneConfigurationContent.bin")).unwrap();
    assert!(scc_bin.contains("<Metadata>Catalog.CovTemplate</Metadata>"));

    // Mixed EOL in MobileApplicationContent.scc must still fail closed.
    let scc_mixed = scc_lf.replacen('\n', "\r\n", 1);
    fs::write(
        input.join("src/Configuration/MobileApplicationContent.scc"),
        &scc_mixed,
    )
    .unwrap();
    let rejected = temp.0.join("rejected-scc");
    let result = run_profiles(&input, &rejected, "edt", "xml", profiles, &[]);
    assert_eq!(result.status.code(), Some(2));
    assert!(!rejected.exists());
}
