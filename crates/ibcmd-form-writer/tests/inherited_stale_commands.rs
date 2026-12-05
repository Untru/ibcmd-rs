use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::pack_native_adopted_form_with_bindings;
use ibcmd_module_blob::inflate_raw;
use ibcmd_xml::source_defaults::project_stale_base_form_commands;

const ADOPTED: &str = include_str!("fixtures/inherited-stale-command/adopted.xml");
const MAIN: &str = include_str!("fixtures/inherited-stale-command/main.xml");

#[test]
fn obsolete_snapshot_only_commands_reproduce_the_native_empty_slots() -> anyhow::Result<()> {
    let packed = pack_native_adopted_form_with_bindings(
        ADOPTED.as_bytes(),
        None,
        None,
        None,
        MAIN.as_bytes(),
    )?;
    let plain = inflate_raw(&packed.blob)?;
    let body = parse_form_body_plain(std::str::from_utf8(&plain)?)?;
    let snapshot = parse_form_body_plain(body.trailing[6].trim())?;
    for layout in [body.layout, snapshot.layout] {
        for button in ["SplitButton", "ImportButton"] {
            assert!(layout.contains(&format!("\"{button}\",{{1,0}},1,{{0}}")));
        }
    }
    let projected = String::from_utf8(
        project_stale_base_form_commands(ADOPTED.as_bytes(), MAIN.as_bytes()).unwrap(),
    )?;
    assert_eq!(projected.matches("<CommandName>0</CommandName>").count(), 4);
    assert!(!projected.contains("Form.Command."));
    Ok(())
}

#[test]
fn a_command_is_projected_only_for_the_unique_inherited_button_identity() -> anyhow::Result<()> {
    // Leave only the first unresolved command to isolate each negative case.
    let adopted = ADOPTED.replace(
        "<CommandName>Form.Command.PreviousImport</CommandName>",
        "<CommandName>0</CommandName>",
    );
    let own_edit = adopted.replacen(
        "<ExtendedTooltip name=\"SplitButtonTip\"",
        "<CommandName>Form.Command.OwnEdit</CommandName><ExtendedTooltip name=\"SplitButtonTip\"",
        1,
    );
    let duplicate = MAIN.replace(
        "</ChildItems>",
        "<Button name=\"DifferentButton\" id=\"43\"/></ChildItems>",
    );
    let wrong_id = MAIN.replace(
        "name=\"SplitButton\" id=\"43\"",
        "name=\"SplitButton\" id=\"44\"",
    );
    let different_parent = MAIN
        .replace(
            "<ChildItems>",
            "<ChildItems><UsualGroup id=\"20\" name=\"Group\"><ChildItems>",
        )
        .replace("</ChildItems>", "</ChildItems></UsualGroup></ChildItems>");
    let declared = MAIN.replace("CurrentSplit", "PreviousSplit");
    let undeclared = MAIN.replace("name=\"CurrentSplit\" id=\"1\"", "name=\"Other\" id=\"1\"");
    let qualified_declaration = adopted.replace(
        "</BaseForm>",
        "<lf:Commands xmlns:lf=\"http://v8.1c.ru/8.3/xcf/logform\"><lf:Command name=\"PreviousSplit\" id=\"12\"/></lf:Commands></BaseForm>",
    );
    let qualified_control = MAIN.replace(
        "</ChildItems>",
        "<lf:Button xmlns:lf=\"http://v8.1c.ru/8.3/xcf/logform\" name=\"DifferentButton\" id=\"43\"/></ChildItems>",
    );
    for (extension, main) in [
        (own_edit.as_str(), MAIN),
        (adopted.as_str(), duplicate.as_str()),
        (adopted.as_str(), wrong_id.as_str()),
        (adopted.as_str(), different_parent.as_str()),
        (adopted.as_str(), declared.as_str()),
        (adopted.as_str(), undeclared.as_str()),
        (qualified_declaration.as_str(), MAIN),
        (adopted.as_str(), qualified_control.as_str()),
    ] {
        assert!(project_stale_base_form_commands(extension.as_bytes(), main.as_bytes()).is_none());
    }
    let error = pack_native_adopted_form_with_bindings(
        own_edit.as_bytes(),
        None,
        None,
        None,
        MAIN.as_bytes(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("Form.Command.OwnEdit"));
    Ok(())
}
