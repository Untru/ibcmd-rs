use ibcmd_xml::extension_root::configuration_child_references;

#[test]
fn adjacent_common_modules_1066() {
    let xml = include_bytes!(
        "../../../tests/fixtures/1c-fixtures/tools/coverage/trial_inputs/reports/1066-adjacent.xml"
    );
    let children = configuration_child_references(xml).unwrap();
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].kind, "CommonModule");
    assert_eq!(children[1].kind, "CommonModule");
    assert_eq!(children[0].name, "ProbeFirst");
    assert_eq!(children[1].name, "ProbeSecond");
}
