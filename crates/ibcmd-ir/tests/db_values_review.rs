use anyhow::Result;
use ibcmd_format_schema::{ObjectKind, ProfileId, basic_feature, common_command};
use ibcmd_ir::brace_codec::encode_common_command_row;
use ibcmd_ir::edt_codec::{decode_edt_mdo, encode_edt_mdo};
use ibcmd_ir::xml_codec::decode_metadata_xml;
use ibcmd_ir::{IrObject, IrValue, MapResolver, TypedValueIr};

const PROFILE: ProfileId = ProfileId::V8_3_27;

fn read_catalog(properties: &str) -> Result<IrObject> {
    let source = format!(
        r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"
        xmlns:core="http://g5.1c.ru/v8/dt/mcore" xmlns:x="http://www.w3.org/2001/XMLSchema-instance"
        uuid="11111111-1111-4111-8111-111111111111"><name>Items</name>
        <attributes uuid="22222222-2222-4222-8222-222222222222"><name>Flag</name>
        {properties}</attributes></mdclass:Catalog>"#
    );
    decode_edt_mdo(source.as_bytes(), ObjectKind::Catalog, PROFILE)
}

#[test]
fn edt_type_uses_the_in_scope_instance_namespace() -> Result<()> {
    let source = r#"<fillValue x:type="core:BooleanValue"><value>true</value></fillValue>"#;
    let object = read_catalog(source)?;
    assert_eq!(
        object.children[0].get(basic_feature::F_FILL_VALUE),
        Some(&IrValue::TypedValue(TypedValueIr::Bool(true)))
    );
    let shadowed = source.replace("x:type=", r#"xmlns:x="urn:other" x:type="#);
    assert!(read_catalog(&shadowed).is_err());
    Ok(())
}

#[test]
fn edt_boolean_defaults_only_when_value_is_absent() -> Result<()> {
    for (body, expected) in [
        ("", false),
        ("<value>false</value>", false),
        ("<value>true</value>", true),
    ] {
        let object = read_catalog(&format!(
            r#"<fillValue xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="core:BooleanValue">{body}</fillValue>"#
        ))?;
        assert_eq!(
            object.children[0].get(basic_feature::F_FILL_VALUE),
            Some(&IrValue::TypedValue(TypedValueIr::Bool(expected)))
        );
    }
    for bad in ["invalid", ""] {
        let err = read_catalog(&format!(r#"<fillValue xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="core:BooleanValue"><value>{bad}</value></fillValue>"#)).unwrap_err();
        assert!(err.to_string().contains("BooleanValue"));
    }
    Ok(())
}

#[test]
fn edt_zero_link_keeps_its_field_and_non_default_item() -> Result<()> {
    let object = read_catalog("<linkByType><linkItem>1</linkItem><field/></linkByType>")?;
    let edt = encode_edt_mdo(&object, PROFILE)?;
    let restored = decode_edt_mdo(edt.as_bytes(), ObjectKind::Catalog, PROFILE)?;
    let id = basic_feature::F_LINK_BY_TYPE;
    assert!(
        matches!(restored.children[0].get(id), Some(IrValue::LinkByType(Some(link))) if link.data_path.is_empty() && link.link_item == "1")
    );
    assert_eq!(restored.children[0].get(id), object.children[0].get(id));
    Ok(())
}

#[test]
fn common_command_tooltip_crlf_is_encoded_once() -> Result<()> {
    let xml = concat!(
        "<MetaDataObject xmlns:v8=\"http://v8.1c.ru/8.1/data/core\"><CommonCommand uuid=\"11111111-1111-4111-8111-111111111111\">",
        "<Properties><Name>Open</Name><ToolTip><v8:item><v8:lang>en</v8:lang><v8:content>A\r\nB</v8:content></v8:item></ToolTip>",
        "<Picture/><Representation>Auto</Representation><Shortcut/><IncludeHelpInContents>false</IncludeHelpInContents>",
        "<Group>0:00000000-0000-0000-0000-000000000000</Group><CommandParameterType/><ModifiesData>false</ModifiesData>",
        "<ParameterUseMode>Single</ParameterUseMode><OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>",
        "</Properties></CommonCommand></MetaDataObject>"
    );
    let object = decode_metadata_xml(xml.as_bytes(), ObjectKind::CommonCommand, PROFILE, true)?;
    assert_eq!(
        object.get(common_command::F_TOOLTIP),
        Some(&IrValue::Localized(vec![("en".into(), "A\nB".into())]))
    );
    let escaped = xml.replace("A\r\nB", "A&#xD;\nB");
    let explicit =
        decode_metadata_xml(escaped.as_bytes(), ObjectKind::CommonCommand, PROFILE, true)?;
    assert_eq!(
        explicit.get(common_command::F_TOOLTIP),
        Some(&IrValue::Localized(vec![("en".into(), "A\r\nB".into())]))
    );
    let row = encode_common_command_row(&object, PROFILE, &MapResolver::default())?;
    fn contains_tooltip(node: &ibcmd_restructure::brace::Brace) -> bool {
        node.as_str() == Some("A\r\nB")
            || node
                .as_list()
                .is_some_and(|items| items.iter().any(contains_tooltip))
    }
    assert!(contains_tooltip(&row));
    Ok(())
}
