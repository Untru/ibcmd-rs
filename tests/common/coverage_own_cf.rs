//! Rebuild the same small source tree in each dialect. An archive saved by
//! the platform can still contain earlier headers throughout its descriptors.

use super::{DUMP_INFO, cf_export, coverage_paths, read_tree};
use crate::common::Scratch;
use ibcmd_xml::config_dump_info::ConfigDumpInfo;
use std::{fs, path::Path, process::Command};

#[path = "owner_members.rs"]
#[expect(dead_code, reason = "only individual attributes are needed here")]
mod owner_members;

const FORMS: &str = "Catalogs/CovStandardObjectBindings/Forms";
const FLOW: &str = "BusinessProcesses/CovAddressedProcess/Ext/Flowchart.xml";
const RIGHTS: &str = "Roles/CovTemplate/Ext/Rights.xml";
const METHOD: &str = "HTTPService.CovTemplate.URLTemplate.Items.Method.Fetch";

fn write_source(root: &Path, version: &str) {
    let native = coverage_paths::root().join("coverage/8.3.27.2214/combined/native");
    let read = |path: &str| {
        fs::read_to_string(native.join(path))
            .unwrap()
            .replace("version=\"2.20\"", &format!("version=\"{version}\""))
    };
    let write = |path: &str, xml: &str| {
        let target = root.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, xml).unwrap();
    };
    let mut configuration = read("Configuration.xml");
    let start = configuration.find("<ChildObjects>").unwrap() + "<ChildObjects>".len();
    let end = configuration.find("</ChildObjects>").unwrap();
    configuration.replace_range(
        start..end,
        concat!(
            "<Language>Русский</Language><Language>English</Language>",
            "<Role>CovTemplate</Role>",
            "<HTTPService>CovTemplate</HTTPService>",
            "<Catalog>CovStandardObjectBindings</Catalog>",
            "<InformationRegister>CovTemplate</InformationRegister>",
            "<BusinessProcess>CovAddressedProcess</BusinessProcess>",
            "<Task>CovAddressedTask</Task>"
        ),
    );
    write("Configuration.xml", &configuration);
    for path in [
        "Languages/Русский.xml",
        "Languages/English.xml",
        "Roles/CovTemplate.xml",
        "BusinessProcesses/CovAddressedProcess.xml",
        FLOW,
    ] {
        write(path, &read(path));
    }

    let mut link =
        owner_members::attribute_xml("a1000000-0000-4000-8000-000000000001", "Related", true);
    let start = link.find("<Type>").unwrap();
    let end = link.find("</Type>").unwrap() + "</Type>".len();
    link.replace_range(
        start..end,
        "<Type><v8:Type>cfg:CatalogRef.CovStandardObjectBindings</v8:Type></Type>",
    );
    let link = link.replace(
        r#"<FillValue xsi:type="xs:string"/>"#,
        r#"<FillValue xsi:nil="true"/>"#,
    );
    let catalog = "Catalogs/CovStandardObjectBindings.xml";
    write(
        catalog,
        &read(catalog).replace("<ChildObjects>", &format!("<ChildObjects>{link}")),
    );
    let register = "InformationRegisters/CovTemplate.xml";
    write(
        register,
        &read(register).replace("<Master>false</Master>", "<Master>true</Master>"),
    );
    for form in ["InputForm", "LabelForm"] {
        let descriptor = format!("{FORMS}/{form}.xml");
        write(&descriptor, &read(&descriptor));
        let body = format!("{FORMS}/{form}/Ext/Form.xml");
        let mut xml = read(&body).replace("Object.Code", "Object.Related.Code");
        assert!(xml.contains("<DataPath>Object.Related.Code</DataPath>"));
        if form == "InputForm" {
            xml = xml.replace("</Form>", concat!(
                "<CommandInterface><NavigationPanel><Item>",
                "<Command>InformationRegister.CovTemplate.StandardCommand.OpenByValue.CovDimension</Command>",
                "<Type>Added</Type><CommandGroup>FormNavigationPanelGoTo</CommandGroup>",
                "</Item></NavigationPanel></CommandInterface></Form>"
            ));
        }
        write(&body, &xml);
    }

    // The task's ordinary attribute must never appear among the four
    // addressing attributes of the activity, even with a nil value.
    let ordinary =
        owner_members::attribute_xml("a1000000-0000-4000-8000-000000000002", "Memo", false);
    let task = "Tasks/CovAddressedTask.xml";
    write(
        task,
        &read(task).replace("<ChildObjects>", &format!("<ChildObjects>{ordinary}")),
    );

    let service = "HTTPServices/CovTemplate.xml";
    let route = r#"<URLTemplate uuid="a1000000-0000-4000-8000-000000000003">
        <Properties><Name>Items</Name><Synonym/><Comment/><Template>/items</Template></Properties>
        <ChildObjects><Method uuid="a1000000-0000-4000-8000-000000000004">
        <Properties><Name>Fetch</Name><Synonym/><Comment/><HTTPMethod>GET</HTTPMethod>
        <Handler>HandleFetch</Handler></Properties></Method></ChildObjects></URLTemplate>"#;
    write(
        service,
        &owner_members::append_children(&read(service), route),
    );
    write(
        RIGHTS,
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<Rights xmlns="http://v8.1c.ru/8.2/roles" version="{version}">
    <setForNewObjects>false</setForNewObjects>
    <setForAttributesByDefault>true</setForAttributesByDefault>
    <independentRightsOfChildObjects>false</independentRightsOfChildObjects>
    <object><name>{METHOD}</name><right><name>Use</name><value>true</value></right></object>
</Rights>"#
        ),
    );
}

fn compare_element(source: &Path, output: &Path, path: &str, tag: &str) {
    let elements = |tree: &Path| {
        let xml = fs::read_to_string(tree.join(path)).unwrap();
        xml.split(&format!("<{tag}>"))
            .skip(1)
            .map(|part| {
                let (body, _) = part.split_once(&format!("</{tag}>")).unwrap();
                body.lines().map(str::trim).collect::<String>()
            })
            .collect::<Vec<_>>()
    };
    let expected = elements(source);
    assert!(!expected.is_empty(), "{path} {tag}");
    assert_eq!(elements(output), expected, "{path} {tag}");
}

fn round_trip(platform: &str, version: &str) {
    let scratch = Scratch::new("ibcmd-own-cf");
    let source = scratch.join("source");
    let archive = scratch.join("snapshot.cf");
    let output = scratch.join("export");
    write_source(&source, version);
    let build = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap", "--platform", platform])
        .arg(&source)
        .arg(&archive)
        .env("PATH", "")
        .env("IBCMD_RS_REPORT_ISSUE", "0")
        .env("IBCMD_RS_TELEMETRY", "0")
        .output()
        .unwrap();
    assert!(build.status.success(), "{platform}: {build:?}");
    let exported = cf_export(&archive, &output, version).unwrap();
    assert_eq!(exported.refusal, None, "{platform}");
    for path in read_tree(&source).keys() {
        assert!(
            exported.files.contains_key(path),
            "{platform} missing {path}"
        );
    }
    let input = format!("{FORMS}/InputForm/Ext/Form.xml");
    let label = format!("{FORMS}/LabelForm/Ext/Form.xml");
    compare_element(&source, &output, &label, "DataPath");
    compare_element(&source, &output, &input, "DataPath");
    compare_element(&source, &output, &input, "NavigationPanel");
    compare_element(&source, &output, FLOW, "AddressingAttributes");
    compare_element(&source, &output, RIGHTS, "object");
    let info = ConfigDumpInfo::parse(&fs::read(output.join(DUMP_INFO)).unwrap()).unwrap();
    assert_eq!(info.format_version.as_deref(), Some(version));
    assert!(
        info.entries
            .iter()
            .flat_map(|e| &e.children)
            .any(|child| child.name == METHOD)
    );
}

#[test]
fn own_cf_220() {
    round_trip("8.3.27", "2.20");
}

#[test]
fn own_cf_221() {
    round_trip("8.5.1", "2.21");
}

#[test]
fn own_cf_222() {
    round_trip("8.5.4", "2.22");
}
