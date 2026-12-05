use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::pack_native_adopted_form_with_bindings;
use ibcmd_module_blob::inflate_raw;

const FORM: &str = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" version="2.20">"#;

fn body(adopted: &str, inherited: &str) -> anyhow::Result<Vec<u8>> {
    let packed = pack_native_adopted_form_with_bindings(
        adopted.as_bytes(),
        None,
        None,
        None,
        inherited.as_bytes(),
    )?;
    inflate_raw(&packed.blob)
}

#[test]
fn standard_commands_use_the_matching_inherited_dynamic_list() -> anyhow::Result<()> {
    const TABLE: &str = include_str!("fixtures/inherited-standard-commands/table.xml");
    let inherited = format!(
        r#"{FORM}
<AutoCommandBar name="FormCommandBar" id="-1"/>
<ChildItems><Table name="List" id="1"><DataPath>List</DataPath></Table></ChildItems>
<Attributes><Attribute id="8" name="List">
    <Type><v8:Type>cfg:DynamicList</v8:Type></Type>
    <MainAttribute>true</MainAttribute>
</Attribute></Attributes>
</Form>"#
    );
    let adopted = format!(
        r#"{FORM}
<AutoCommandBar name="FormCommandBar" id="-1"/>
<CommandSet><ExcludedCommand>Copy</ExcludedCommand><ExcludedCommand>ChangeHistory</ExcludedCommand></CommandSet>
<ChildItems>
    {TABLE}
    <Button name="CreateItem" id="21">
        <Type>UsualButton</Type>
        <CommandName>Form.Item.List.StandardCommand.Create</CommandName>
        <ExtendedTooltip name="CreateItemTip" id="22"/>
    </Button>
</ChildItems>
<Attributes/>
</Form>"#
    );
    let packed = body(&adopted, &inherited)?;
    let parsed = parse_form_body_plain(std::str::from_utf8(&packed)?)?;
    assert!(
        parsed.layout.contains(
            "{2,342c531d-dc73-458a-8ac4-6a746916a33b,c9abb6b0-eafd-4505-8312-9a7b6888cbf3}"
        )
    );
    assert!(
        parsed
            .layout
            .contains("{1,33b7b9cd-6979-4435-8c58-d9bc8250edec}")
    );
    assert!(
        parsed
            .layout
            .contains("{1,0f8d6d98-2f8b-405a-b8b3-0538e9d95da5}")
    );
    assert!(!parsed.trailing[0].contains("\"List\""));

    let other = inherited.replace(r#"name="List" id="1""#, r#"name="List" id="101""#);
    let refusal = body(&adopted, &other).unwrap_err().to_string();
    assert!(refusal.contains("DynamicListStandardSettings"), "{refusal}");
    Ok(())
}

#[test]
fn form_standard_commands_use_the_inherited_main_attribute_class() -> anyhow::Result<()> {
    for (kind, name, expected) in [
        (
            "InformationRegisterRecordManager.Sample",
            "Copy",
            "{1,68baa1bc-edd1-4d9b-ad80-1d53fb8a7988}",
        ),
        (
            "DocumentObject.Sample",
            "Post",
            "{0,3b8cedbc-8e74-4017-b901-d14b09f32f7a}",
        ),
    ] {
        let inherited = format!(
            r#"{FORM}
<AutoCommandBar name="FormCommandBar" id="-1"/>
<Attributes><Attribute id="8" name="Object">
    <Type><v8:Type>cfg:{kind}</v8:Type></Type>
    <MainAttribute>true</MainAttribute>
</Attribute></Attributes>
</Form>"#
        );
        let commands = if name == "Copy" {
            "<CommandSet><ExcludedCommand>Copy</ExcludedCommand></CommandSet>".to_owned()
        } else {
            r#"<ChildItems><Button name="PostDocument" id="1">
    <Type>UsualButton</Type>
    <CommandName>Form.StandardCommand.Post</CommandName>
    <ExtendedTooltip name="PostTip" id="2"/>
</Button></ChildItems>"#
                .to_owned()
        };
        let adopted = format!(
            r#"{FORM}
<AutoCommandBar name="FormCommandBar" id="-1"/>
{commands}
<Attributes/>
</Form>"#
        );
        let packed = body(&adopted, &inherited)?;
        let parsed = parse_form_body_plain(std::str::from_utf8(&packed)?)?;
        assert!(parsed.layout.contains(expected), "{kind} {name}");
        assert!(!parsed.trailing[0].contains("\"Object\""));
    }
    Ok(())
}
