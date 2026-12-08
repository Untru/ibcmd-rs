use super::{ConfigurationContainedObject, insert_configuration_internal_info_xml};

#[test]
fn configuration_internal_info_uses_verified_section_rule() {
    let mut xml =
        "<Configuration>\r\n\t\t<Properties>\r\n\t\t</Properties>\r\n</Configuration>".to_owned();
    insert_configuration_internal_info_xml(
        &mut xml,
        &[ConfigurationContainedObject {
            class_id: "class".to_owned(),
            object_id: "object".to_owned(),
        }],
    )
    .unwrap();
    assert!(
        xml.find("<InternalInfo>").unwrap() < xml.find("<Properties>").unwrap(),
        "verified InternalInfo section must precede Properties"
    );
    assert!(xml.contains("<xr:ContainedObject>"));
}
