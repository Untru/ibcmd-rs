use std::fs;
use std::path::{Path, PathBuf};

use ibcmd_edt::{ConversionOptions, read_directory_project, read_directory_source};

fn opts_221() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".to_owned(),
        xml_dialect: "2.21".to_owned(),
        runtime_version: Some("8.5.1".to_owned()),
    }
}

fn copy_fixture(root: &Path) -> PathBuf {
    let source = root.join("native");
    let fixture = ibcmd_edt::read_xml_source(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/subsystem-ci/src"
        ),
        ibcmd_edt::ReaderLimits::default(),
    )
    .expect("read fixture");
    for entry in fixture.entries() {
        let path = source.join(entry.path().as_str());
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, entry.bytes()).expect("write");
    }
    source
}

fn sample_interface_xml(name: &str, uuid: &str) -> String {
    format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" version=\"2.21\">\r\n\
\t<Interface uuid=\"{uuid}\">\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>{name}</Name>\r\n\
\t\t\t<Synonym/>\r\n\
\t\t\t<Comment/>\r\n\
\t\t\t<Switchable>true</Switchable>\r\n\
\t\t</Properties>\r\n\
\t</Interface>\r\n\
</MetaDataObject>\r\n"
    )
}

#[test]
fn interfaces_roundtrip_typed_and_fail_closed_on_mismatch() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = copy_fixture(tmp.path());

    // Declare <Interface>CovMain</Interface> in Configuration.xml and write Interfaces/CovMain.xml.
    let cfg_path = src.join("Configuration.xml");
    let cfg = fs::read_to_string(&cfg_path).expect("read Configuration.xml");
    let updated_cfg = cfg.replace(
        "<Subsystem>ПодсистемаКИ</Subsystem>",
        "<Subsystem>ПодсистемаКИ</Subsystem>\r\n\t\t\t<Interface>CovMain</Interface>",
    );
    assert_ne!(cfg, updated_cfg);
    fs::write(&cfg_path, updated_cfg).expect("write Configuration.xml");
    fs::create_dir_all(src.join("Interfaces")).expect("mkdir Interfaces");
    fs::write(
        src.join("Interfaces/CovMain.xml"),
        sample_interface_xml("CovMain", "11111111-2222-3333-4444-555555555555"),
    )
    .expect("write interface");

    // XML -> EDT
    let edt_dir = tmp.path().join("edt");
    let tree = read_directory_source(&src).expect("read source");
    let conv = tree.xml_to_edt(&opts_221()).expect("xml_to_edt");
    conv.verify().expect("verify edt");
    conv.publish_new(&edt_dir).expect("publish edt");
    assert!(
        edt_dir.join("unknown/Interfaces/CovMain.xml").is_file(),
        "Interfaces sidecar should be placed under unknown/Interfaces/"
    );

    // Strip provenance -> typed EDT -> XML
    fs::remove_dir_all(edt_dir.join(".ibcmd-provenance")).expect("strip provenance");
    let xml_back = tmp.path().join("xml-back");
    let proj = read_directory_project(&edt_dir).expect("read edt");
    let back = proj.edt_to_xml(&opts_221()).expect("edt_to_xml");
    back.verify().expect("verify xml back");
    back.publish_new(&xml_back).expect("publish xml back");
    assert!(xml_back.join("Interfaces/CovMain.xml").is_file());
    let back_cfg = fs::read_to_string(xml_back.join("Configuration.xml")).expect("read back cfg");
    assert!(back_cfg.contains("<Interface>CovMain</Interface>"));

    // Fail-closed 1: missing unknown/Interfaces/CovMain.xml must error.
    fs::remove_file(edt_dir.join("unknown/Interfaces/CovMain.xml")).expect("rm");
    let missing_err = read_directory_project(&edt_dir)
        .expect("read edt")
        .edt_to_xml(&opts_221())
        .expect_err("missing interface must fail");
    assert!(
        missing_err.to_string().contains("CovMain"),
        "expected missing interface name in error, got: {missing_err}"
    );

    // Fail-closed 2: mismatched <Name> inside Interfaces/CovMain.xml must error.
    fs::write(
        src.join("Interfaces/CovMain.xml"),
        sample_interface_xml("WrongName", "11111111-2222-3333-4444-555555555555"),
    )
    .expect("write mismatched interface");
    let mismatch_err = read_directory_source(&src)
        .expect("read src")
        .xml_to_edt(&opts_221())
        .expect_err("mismatched interface name must fail");
    assert!(
        mismatch_err.to_string().contains("Interfaces/CovMain.xml"),
        "expected interface path in error, got: {mismatch_err}"
    );
}

#[test]
fn client_application_interface_panel_height_roundtrips() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = copy_fixture(tmp.path());
    let cai = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<ClientApplicationInterface xmlns=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"InterfaceLayouter\">\r\n\
\t<top>\r\n\
\t\t<panel id=\"00000000-0000-0000-0000-000000000009\">\r\n\
\t\t\t<uuid>cbab57f2-a0f3-4f0a-89ea-4cb19570ab75</uuid>\r\n\
\t\t\t<height>2</height>\r\n\
\t\t</panel>\r\n\
\t</top>\r\n\
\t<left>\r\n\
\t\t<panel id=\"00000000-0000-0000-0000-00000000000a\">\r\n\
\t\t\t<uuid>b553047f-c9aa-4157-978d-448ecad24248</uuid>\r\n\
\t\t</panel>\r\n\
\t</left>\r\n\
\t<panelDef id=\"b553047f-c9aa-4157-978d-448ecad24248\"/>\r\n\
\t<panelDef id=\"13322b22-3960-4d68-93a6-fe2dd7f28ca3\"/>\r\n\
\t<panelDef id=\"c933ac92-92cd-459d-81cc-e0c8a83ced99\"/>\r\n\
\t<panelDef id=\"cbab57f2-a0f3-4f0a-89ea-4cb19570ab75\"/>\r\n\
\t<panelDef id=\"b2735bd3-d822-4430-ba59-c9e869693b24\"/>\r\n\
</ClientApplicationInterface>";
    fs::create_dir_all(src.join("Ext")).expect("mkdir Ext");
    fs::write(src.join("Ext/ClientApplicationInterface.xml"), cai).expect("write cai");

    let edt_dir = tmp.path().join("edt");
    let conv = read_directory_source(&src)
        .expect("read src")
        .xml_to_edt(&opts_221())
        .expect("xml_to_edt");
    conv.publish_new(&edt_dir).expect("publish edt");

    let cai_edt =
        fs::read_to_string(edt_dir.join("src/Configuration/ClientApplicationInterface.cai"))
            .expect("read .cai");
    assert!(
        cai_edt.contains("height=\"2\""),
        "expected height=\"2\" in EDT .cai, got:\n{cai_edt}"
    );

    fs::remove_dir_all(edt_dir.join(".ibcmd-provenance")).expect("strip provenance");
    let xml_back = tmp.path().join("xml-back");
    read_directory_project(&edt_dir)
        .expect("read edt")
        .edt_to_xml(&opts_221())
        .expect("edt_to_xml")
        .publish_new(&xml_back)
        .expect("publish xml back");
    let back_cai = fs::read_to_string(xml_back.join("Ext/ClientApplicationInterface.xml"))
        .expect("read back cai");
    assert!(
        back_cai.contains("<height>2</height>"),
        "expected <height>2</height> in back XML, got:\n{back_cai}"
    );
}
