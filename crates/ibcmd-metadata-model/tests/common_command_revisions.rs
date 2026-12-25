//! `CommonCommand` schema inheritance, historical-record reader and codecs.

use ibcmd_format_schema::common_command as layout;
use ibcmd_format_schema::md_object::{
    F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass, class_schema,
};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema};
use ibcmd_ir::brace_codec::{decode_common_command_row, encode_common_command_row};
use ibcmd_ir::ir::{IrValue, MapResolver};
use ibcmd_metadata_model::metadata_model::brace::parse_row;
use ibcmd_metadata_model::metadata_model::export::{ExportContext, NameIndex, export_descriptor};
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};

const U: &str = "11111111-2222-4333-8444-555555555555";
const GROUP: &str = "11111111-2222-4333-8444-666666666666";
const NIL: &str = "00000000-0000-0000-0000-000000000000";
const CLASS: &str = "078a6af8-d22c-4248-9c33-7e90075a3d2c";

fn header(revision: &str) -> String {
    match revision {
        "V0" => format!("{{0,{{0,0,{U}}},\"Команда\",{{0}},\"\"}}"),
        "V1" => format!("{{1,{{0,0,{U}}},\"Команда\",{{0}},\"\",0,0}}"),
        "V2" => format!("{{2,{{1,0,{U}}},\"Команда\",{{0}},\"\",0,0,{NIL}}}"),
        "V3" => format!("{{3,{{1,0,{U}}},\"Команда\",{{0}},\"\",0,0,{NIL},0}}"),
        other => panic!("bad header revision {other}"),
    }
}

fn picture(revision: &str) -> &'static str {
    match revision {
        "3" => "{3,0,{0},\"\",-1,-1,1,0}",
        "4" => "{4,0,{0},\"\",-1,-1,1,0,\"\"}",
        other => panic!("bad picture revision {other}"),
    }
}

fn payload(envelope: &str, record: &str, picture_rev: &str, header_rev: &str) -> String {
    let mut details = vec![
        record.to_owned(),
        picture(picture_rev).to_owned(),
        "1".to_owned(),
        "{1,\"ru\",\"Подсказка\"}".to_owned(),
        "1".to_owned(),
        "{0,80,12}".to_owned(),
        "0".to_owned(),
        format!("{{1,{GROUP}}}"),
        "{\"Pattern\"}".to_owned(),
        header(header_rev),
        "1".to_owned(),
        "1".to_owned(),
    ];
    if record == "9" {
        // MakeDisable (1); revisions 7/8 default to Auto (0).
        details.push("1".to_owned());
    }
    format!(
        "{{2,{{{envelope},{{2,{U},{CLASS}}},{{{}}}}}}}",
        details.join(",")
    )
}

fn canonical_row(behavior: &str) -> String {
    let details = [
        "9",
        picture("4"),
        "1",
        "{1,\"ru\",\"Подсказка\"}",
        "1",
        "{0,80,12}",
        "0",
        "{1,11111111-2222-4333-8444-666666666666}",
        "{\"Pattern\"}",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain([
        header("V3"),
        "1".to_owned(),
        "1".to_owned(),
        behavior.to_owned(),
    ])
    .collect::<Vec<_>>();
    format!("{{2,{{1,{{2,{U},{CLASS}}},{{{}}}}}}}", details.join(","))
}

fn canonical_root(behavior: &str) -> String {
    format!("{{1,{},0}}", canonical_row(behavior))
}

#[test]
fn common_command_class_inherits_basic_command_and_md_object() {
    let basic = class_schema(MdClass::BasicCommand).expect("BasicCommand class");
    let command = class_schema(MdClass::CommonCommand).expect("CommonCommand class");
    assert!(basic.is_abstract);
    assert_eq!(basic.parents, &[MdClass::MdObject]);
    assert_eq!(command.parents, &[MdClass::BasicCommand]);
    assert!(!command.is_abstract);
    assert!(basic.header.is_none());
    assert!(command.header.is_none());
    assert!(
        basic
            .fields
            .iter()
            .any(|field| field.id == layout::F_COMMAND_PARAMETER_TYPE)
    );
    assert!(
        basic
            .transient
            .iter()
            .any(|field| field.edt_tag == "commandModule")
    );
    assert!(
        command
            .transient
            .iter()
            .any(|field| field.edt_tag == "help")
    );

    let schema = ResolvedSchema::resolve(ObjectKind::CommonCommand, ProfileId::V8_3_27);
    for id in [
        F_NAME,
        F_SYNONYM,
        F_COMMENT,
        F_OBJECT_BELONGING,
        F_EXTENDED_OBJECT,
        layout::F_GROUP,
        layout::F_REPRESENTATION,
        layout::F_TOOLTIP,
        layout::F_PICTURE,
        layout::F_SHORTCUT,
        layout::F_INCLUDE_HELP_IN_CONTENTS,
        layout::F_COMMAND_PARAMETER_TYPE,
        layout::F_PARAMETER_USE_MODE,
        layout::F_MODIFIES_DATA,
        layout::F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
    ] {
        assert!(
            schema.field(id).is_some(),
            "missing inherited field {}",
            id.0
        );
    }
    let xml_order: Vec<&str> = schema
        .xml_fields_in_order()
        .into_iter()
        .map(|field| field.xml.tag)
        .collect();
    assert_eq!(
        xml_order,
        vec![
            "ObjectBelonging",
            "Name",
            "Synonym",
            "Comment",
            "ExtendedConfigurationObject",
            "Group",
            "Representation",
            "ToolTip",
            "Picture",
            "Shortcut",
            "IncludeHelpInContents",
            "CommandParameterType",
            "ParameterUseMode",
            "ModifiesData",
            "OnMainServerUnavalableBehavior",
        ]
    );
    let edt_order: Vec<&str> = schema
        .edt_fields_in_order()
        .into_iter()
        .map(|field| field.edt.expect("EDT binding").tag)
        .collect();
    assert_eq!(
        edt_order,
        vec![
            "name",
            "synonym",
            "comment",
            "objectBelonging",
            "extendedConfigurationObject",
            "group",
            "commandParameterType",
            "parameterUseMode",
            "modifiesData",
            "representation",
            "toolTip",
            "picture",
            "shortcut",
            "includeHelpInContents",
            "onMainServerUnavalableBehavior",
        ]
    );
}

#[test]
fn reads_every_historical_record_layout_and_writes_the_current_one() {
    let cases = [
        // 8.2: envelope 0, details 7, picture 3, header V0
        ("0", "7", "3", "V0", "Auto"),
        // 8.3.12: envelope 1, details 7, picture 4, header V1
        ("1", "7", "4", "V1", "Auto"),
        // 8.3.15: details 8, picture 4, header V2
        ("1", "8", "4", "V2", "Auto"),
        // 8.3.17/8.3.20: details 9, picture 4, header V2/V3
        ("1", "9", "4", "V2", "MakeDisable"),
        ("1", "9", "4", "V3", "MakeDisable"),
    ];
    let resolver = MapResolver::default();
    for (envelope, record, picture_rev, header_rev, behavior) in cases {
        let row = parse_row(
            format!(
                "{{1,{},0}}",
                payload(envelope, record, picture_rev, header_rev)
            )
            .as_bytes(),
        )
        .expect("historical row parses");
        let command = decode_common_command_row(&row, ProfileId::V8_3_27, &resolver)
            .unwrap_or_else(|error| {
                panic!("{envelope}/{record}/{picture_rev}/{header_rev}: {error:#}")
            });
        assert_eq!(command.uuid, U);
        assert_eq!(
            command.get(F_NAME),
            Some(&IrValue::Str("Команда".to_owned()))
        );
        assert!(
            matches!(command.get(layout::F_GROUP), Some(IrValue::StoredCommandGroup(group)) if group.uuid() == GROUP)
        );
        assert_eq!(
            command.get(layout::F_REPRESENTATION),
            Some(&IrValue::Enum(Some("Picture".to_owned())))
        );
        assert_eq!(
            command.get(layout::F_TOOLTIP),
            Some(&IrValue::Localized(vec![(
                "ru".to_owned(),
                "Подсказка".to_owned()
            )]))
        );
        assert_eq!(
            command.get(layout::F_INCLUDE_HELP_IN_CONTENTS),
            Some(&IrValue::Bool(false))
        );
        assert_eq!(
            command.get(layout::F_SHORTCUT),
            Some(&IrValue::Str("Ctrl+Shift+P".to_owned()))
        );
        assert_eq!(
            command.get(layout::F_MODIFIES_DATA),
            Some(&IrValue::Bool(true))
        );
        assert_eq!(
            command.get(layout::F_PARAMETER_USE_MODE),
            Some(&IrValue::Enum(Some("Multiple".to_owned())))
        );
        assert_eq!(
            command.get(layout::F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR),
            Some(&IrValue::Enum(Some(behavior.to_owned())))
        );
        assert_eq!(
            encode_common_command_row(&command, ProfileId::V8_3_27, &resolver).unwrap(),
            parse_row(canonical_root(if behavior == "Auto" { "0" } else { "1" }).as_bytes())
                .unwrap(),
            "canonical projection for {envelope}/{record}/{picture_rev}/{header_rev}"
        );
        let names =
            ibcmd_metadata_model::metadata_model::export::object_names("CommonCommand", &row)
                .unwrap();
        assert_eq!(names.full_name, "CommonCommand.Команда");
        assert_eq!(names.uuid, U);
        assert!(names.children.is_empty());
        assert!(names.types.is_empty());
    }
}

#[test]
fn exports_old_and_current_records_to_the_same_xml() {
    let context = ExportContext {
        names: NameIndex::default(),
        version: "2.20".to_owned(),
        compat: Compat(8, 3, 27),
    };
    let expected =
        export_descriptor("CommonCommand", canonical_root("0").as_bytes(), &context).unwrap();
    assert!(expected.contains("<Name>Команда</Name>"));
    assert!(expected.contains(&format!("<Group>0:{GROUP}</Group>")));
    assert!(expected.contains("<Representation>Picture</Representation>"));
    assert!(expected.contains("<ModifiesData>true</ModifiesData>"));
    let expected_with_behavior =
        export_descriptor("CommonCommand", canonical_root("1").as_bytes(), &context).unwrap();
    assert!(
        expected_with_behavior.contains(
            "<OnMainServerUnavalableBehavior>MakeDisable</OnMainServerUnavalableBehavior>"
        )
    );
    for (envelope, record, picture_rev, header_rev, expected_xml) in [
        ("0", "7", "3", "V0", &expected),
        ("1", "7", "4", "V1", &expected),
        ("1", "8", "4", "V2", &expected),
        ("1", "9", "4", "V3", &expected_with_behavior),
    ] {
        let row = format!(
            "{{1,{},0}}",
            payload(envelope, record, picture_rev, header_rev)
        );
        let exported = export_descriptor("CommonCommand", row.as_bytes(), &context).unwrap();
        assert_eq!(
            &exported, expected_xml,
            "{envelope}/{record}/{picture_rev}/{header_rev}"
        );
    }
}

#[test]
fn all_inherited_fields_roundtrip_through_xml_edt_and_brace() {
    use ibcmd_ir::brace_codec::{decode_common_command_row, encode_common_command_row};
    use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
    use ibcmd_ir::xml_codec::{
        decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver,
    };

    let team = "22222222-3333-4444-8555-666666666666";
    let currency_type = "77777777-8888-4999-8aaa-bbbbbbbbbbbb";
    let mut resolver = MapResolver::default();
    resolver.insert("CommandGroup.Team", team);
    resolver.insert_type("CatalogRef.Валюты", currency_type);
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.21">
  <CommonCommand uuid="{U}">
    <Properties>
      <Name>Команда</Name>
      <Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Команда</v8:content></v8:item></Synonym>
      <Comment>Комментарий</Comment>
      <Group>CommandGroup.Team</Group>
      <Representation>PictureAndText</Representation>
      <ToolTip><v8:item><v8:lang>ru</v8:lang><v8:content>Подсказка</v8:content></v8:item></ToolTip>
      <Picture><xr:Ref>StdPicture.Print</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent><xr:TransparentPixel x="3" y="4"/></Picture>
      <Shortcut>Ctrl+Shift+P</Shortcut>
      <IncludeHelpInContents>true</IncludeHelpInContents>
      <CommandParameterType><v8:Type>cfg:CatalogRef.Валюты</v8:Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Fixed</v8:AllowedLength></v8:StringQualifiers></CommandParameterType>
      <ParameterUseMode>Multiple</ParameterUseMode>
      <ModifiesData>true</ModifiesData>
      <OnMainServerUnavalableBehavior>MakeDisable</OnMainServerUnavalableBehavior>
    </Properties>
  </CommonCommand>
</MetaDataObject>"#
    );
    let object = decode_metadata_xml_with_resolver(
        xml.as_bytes(),
        ObjectKind::CommonCommand,
        ProfileId::V8_5_1,
        true,
        &resolver,
    )
    .expect("decode CommonCommand XML 2.21");
    assert!(
        matches!(object.get(layout::F_GROUP), Some(IrValue::StoredCommandGroup(group)) if group.uuid() == team)
    );
    assert_eq!(
        object.get(layout::F_REPRESENTATION),
        Some(&IrValue::Enum(Some("PictureAndText".to_owned())))
    );
    let Some(IrValue::StoredPicture(print)) = object.get(layout::F_PICTURE) else {
        panic!("missing command picture");
    };
    assert!(print.present && print.load_transparent);
    assert_eq!(print.pixel, (3, 4));
    assert_eq!(
        print.source(),
        &ibcmd_ir::command_storage::PictureSourceIr::Code(
            ibcmd_format_schema::pictures::picture_code("StdPicture.Print").unwrap()
        )
    );
    assert_eq!(
        object.get(layout::F_SHORTCUT),
        Some(&IrValue::Str("Ctrl+Shift+P".to_owned()))
    );
    assert_eq!(
        object.get(layout::F_INCLUDE_HELP_IN_CONTENTS),
        Some(&IrValue::Bool(true))
    );
    assert!(matches!(
        object.get(layout::F_COMMAND_PARAMETER_TYPE),
        Some(IrValue::TypePattern(pattern)) if pattern.as_list().is_some_and(|items| items.len() == 3)
    ));

    let rendered =
        encode_metadata_xml_with_resolver(&object, ProfileId::V8_5_1, &resolver).unwrap();
    assert!(rendered.contains("version=\"2.21\""));
    assert!(rendered.contains("<Group>CommandGroup.Team</Group>"));
    assert!(rendered.contains("<Representation>PictureAndText</Representation>"));
    assert!(rendered.contains("<Shortcut>Ctrl+Shift+P</Shortcut>"));
    assert!(
        rendered.contains(
            "<OnMainServerUnavalableBehavior>MakeDisable</OnMainServerUnavalableBehavior>"
        )
    );
    let from_xml = decode_metadata_xml_with_resolver(
        rendered.as_bytes(),
        ObjectKind::CommonCommand,
        ProfileId::V8_5_1,
        true,
        &resolver,
    )
    .unwrap();
    assert_eq!(from_xml.fields, object.fields);

    let row = encode_common_command_row(&object, ProfileId::V8_5_1, &resolver).unwrap();
    let from_row = decode_common_command_row(&row, ProfileId::V8_5_1, &resolver).unwrap();
    assert_eq!(from_row.uuid, object.uuid);
    assert_eq!(from_row.fields, object.fields);

    let edt = encode_edt_mdo_with_resolver(&object, ProfileId::V8_5_1, &resolver).unwrap();
    assert!(edt.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mdclass:CommonCommand"));
    assert!(edt.contains("<group>CommandGroup.Team</group>"));
    assert!(edt.contains("<shortcut>Ctrl+Shift+P</shortcut>"));
    assert!(edt.contains("<transparentPixel x=\"3\" y=\"4\"/>"));
    assert!(edt.contains("<types>CatalogRef.Валюты</types>"));
    let from_edt = decode_edt_mdo_with_resolver(
        edt.as_bytes(),
        ObjectKind::CommonCommand,
        ProfileId::V8_5_1,
        &resolver,
    )
    .unwrap();
    let mut edt_fields = from_edt.fields.clone();
    assert_eq!(
        edt_fields.remove(&F_OBJECT_BELONGING),
        Some(IrValue::Str("Native".to_owned()))
    );
    assert_eq!(edt_fields, object.fields);
}

#[test]
fn xml_compilation_emits_the_current_record_layout() {
    let xml = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><CommonCommand uuid="{U}"><Properties><Name>Команда</Name><Synonym/><Comment/><Group>0:{GROUP}</Group><Representation>Picture</Representation><ToolTip><v8:item><v8:lang>ru</v8:lang><v8:content>Подсказка</v8:content></v8:item></ToolTip><Picture/><Shortcut/><IncludeHelpInContents>false</IncludeHelpInContents><CommandParameterType/><ParameterUseMode>Multiple</ParameterUseMode><ModifiesData>true</ModifiesData><OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior></Properties></CommonCommand></MetaDataObject>"#
    );
    let context = DescriptorContext::standalone("2.20");
    let row = compile_descriptor(
        "CommonCommand",
        std::path::Path::new("CommonCommands/Команда.xml"),
        xml.as_bytes(),
        &context,
    )
    .expect("compile CommonCommand");
    let parsed = parse_row(&row).expect("compiled row");
    let fields = parsed.as_list().unwrap();
    let payload = fields[1].as_list().unwrap();
    let body = payload[1].as_list().unwrap();
    assert_eq!(body[0].as_atom(), Some("1"));
    let details = body[2].as_list().unwrap();
    assert_eq!(details[0].as_atom(), Some("9"));
    assert_eq!(details.len(), 13);
    let header_node = &details[9];
    assert_eq!(header_node.as_list().unwrap()[0].as_atom(), Some("3"));
    assert_eq!(details[1].as_list().unwrap()[0].as_atom(), Some("4"));
}

struct NoIndex;

impl ibcmd_ir::RefResolver for NoIndex {
    fn name_of(&self, id: &str) -> Option<&str> {
        panic!("premature name lookup for {id}")
    }
    fn uuid_of(&self, name: &str) -> Option<&str> {
        panic!("premature ID lookup for {name}")
    }
}

#[test]
fn command_identity_survives_rename_and_failed_projection() -> anyhow::Result<()> {
    use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
    use ibcmd_ir::si_project::project_common_command_si;
    use ibcmd_ir::xml_codec::{
        decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver,
    };
    use ibcmd_metadata_model::metadata_model::export::CommonCommandDescriptor;

    let image = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let ty = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let row = canonical_root("0")
        .replace(
            picture("4"),
            &format!(r#"{{4,1,{{0,{image}}},"",1,2,0,0,""}}"#),
        )
        .replace(
            r#"{"Pattern"}"#,
            &format!(r##"{{"Pattern",{{"#",{ty}}}}}"##),
        );
    let row = parse_row(row.as_bytes())?;
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let command = decode_common_command_row(&row, profile, &NoIndex)?;
        assert_eq!(encode_common_command_row(&command, profile, &NoIndex)?, row);
        let si = project_common_command_si(&command, profile, &NoIndex)?;
        assert_eq!(si.group, GROUP);
        assert!(
            matches!(si.picture, ibcmd_ir::PictureIr::Ref{reference,..} if reference == format!("0:{image}"))
        );
        let mut names = MapResolver::default();
        names.insert_type("CatalogRef.Area", ty);
        assert!(encode_metadata_xml_with_resolver(&command, profile, &names).is_err());
        names.insert("CommandGroup.Old", GROUP);
        assert!(encode_edt_mdo_with_resolver(&command, profile, &names).is_err());
        names.insert("CommonPicture.Before", image);
        let before = encode_metadata_xml_with_resolver(&command, profile, &names)?;
        assert!(before.contains("CommandGroup.Old") && before.contains("CommonPicture.Before"));
        names.insert("CommandGroup.New", GROUP);
        names.insert("CommonPicture.After", image);
        let xml = encode_metadata_xml_with_resolver(&command, profile, &names)?;
        let edt = encode_edt_mdo_with_resolver(&command, profile, &names)?;
        let transparent = xml.replace(
            "<xr:LoadTransparent>false</xr:LoadTransparent>",
            "<xr:LoadTransparent>true</xr:LoadTransparent>",
        );
        let incompatible = decode_metadata_xml_with_resolver(
            transparent.as_bytes(),
            ObjectKind::CommonCommand,
            profile,
            true,
            &names,
        )?;
        assert!(
            encode_edt_mdo_with_resolver(&incompatible, profile, &names)
                .unwrap_err()
                .to_string()
                .contains("LoadTransparent")
        );
        for text in [&xml, &edt] {
            assert!(text.contains("CommandGroup.New") && text.contains("CommonPicture.After"));
            assert!(text.contains("CatalogRef.Area"));
        }
        let kind = ObjectKind::CommonCommand;
        for imported in [
            decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &names)?,
            decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &names)?,
        ] {
            assert_eq!(
                encode_common_command_row(&imported, profile, &NoIndex)?,
                row
            );
        }
        assert!(
            decode_metadata_xml_with_resolver(before.as_bytes(), kind, profile, true, &names)
                .is_err()
        );
        assert_eq!(encode_common_command_row(&command, profile, &NoIndex)?, row);
    }

    let mut context = ExportContext {
        names: NameIndex::default(),
        version: "2.20".to_owned(),
        compat: Compat(8, 3, 27),
    };
    context.names.add_named_child("CommandGroup.Team", GROUP);
    let (_, command) = CommonCommandDescriptor::prepare(&row, &context.version)?;
    assert!(
        command
            .into_xml(&context)
            .unwrap_err()
            .to_string()
            .contains(image)
    );
    Ok(())
}

#[test]
fn command_keeps_system_group_and_picture_sources_before_indexing() -> anyhow::Result<()> {
    use ibcmd_ir::si_project::project_common_command_si;
    let profile = ProfileId::V8_3_27;
    let group =
        ibcmd_format_schema::form_commands::common_command_group_uuid("FormCommandBarImportant")
            .unwrap();
    for (wire, expected) in [
        (r#"{4,1,{0},"",-1,-1,1,0,""}"#, "0"),
        (r#"{4,1,{-13},"",-1,-1,1,0,""}"#, "StdPicture.Print"),
        (
            r#"{4,1,{0,6ff3ddbd-56e3-4ddf-a5bf-048c1e2dfb2f},"",-1,-1,1,0,""}"#,
            "StdPicture.User",
        ),
        (
            r#"{4,1,{0},"CommonPicture.Literal",-1,-1,1,0,""}"#,
            "CommonPicture.Literal",
        ),
    ] {
        let row = canonical_root("0")
            .replace(GROUP, group)
            .replace(picture("4"), wire);
        let row = parse_row(row.as_bytes())?;
        let command = decode_common_command_row(&row, profile, &NoIndex)?;
        assert_eq!(encode_common_command_row(&command, profile, &NoIndex)?, row);
        assert_eq!(
            project_common_command_si(&command, profile, &NoIndex)?.group,
            group
        );
        let xml =
            ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(&command, profile, &NoIndex)?;
        assert!(xml.contains("<Group>FormCommandBarImportant</Group>"));
        assert!(xml.contains(&format!("<xr:Ref>{expected}</xr:Ref>")));
    }
    Ok(())
}

#[test]
fn command_references_require_top_level_targets_in_both_directions() -> anyhow::Result<()> {
    use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
    use ibcmd_ir::xml_codec::{
        decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver,
    };

    let profile = ProfileId::V8_3_27;
    let kind = ObjectKind::CommonCommand;
    let image = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let row = canonical_root("0").replace(
        picture("4"),
        &format!(r#"{{4,1,{{0,{image}}},"",-1,-1,0,0,""}}"#),
    );
    let row = parse_row(row.as_bytes())?;
    let command = decode_common_command_row(&row, profile, &NoIndex)?;
    let mut names = MapResolver::default();
    names.insert("CommandGroup.Team", GROUP);
    names.insert("CommonPicture.Icon", image);
    let xml = encode_metadata_xml_with_resolver(&command, profile, &names)?;
    let edt = encode_edt_mdo_with_resolver(&command, profile, &names)?;
    // Standalone converters have no project index. Keep qualified names
    // through text conversion so that a later writer can bind them.
    let unbound_edt = ibcmd_ir::edt_codec::decode_edt_mdo(edt.as_bytes(), kind, profile)?;
    let unbound_xml =
        ibcmd_ir::xml_codec::decode_metadata_xml(xml.as_bytes(), kind, profile, true)?;
    for converted in [
        ibcmd_ir::xml_codec::encode_metadata_xml(&unbound_edt, profile)?,
        ibcmd_ir::edt_codec::encode_edt_mdo(&unbound_xml, profile)?,
    ] {
        assert!(converted.contains("CommandGroup.Team"));
        assert!(converted.contains("CommonPicture.Icon"));
    }
    let mut group_only = MapResolver::default();
    group_only.insert("CommandGroup.Team", GROUP);
    for unbound in [unbound_edt, unbound_xml] {
        let error = encode_common_command_row(&unbound, profile, &group_only).unwrap_err();
        assert!(format!("{error:#}").contains("CommonPicture.Icon"));
        assert_eq!(encode_common_command_row(&unbound, profile, &names)?, row);
    }
    for (id, name, invalid) in [
        (
            GROUP,
            "CommandGroup.Team",
            "CommandGroup.Team.Attribute.Code",
        ),
        (GROUP, "CommandGroup.Team", "CommandGroup."),
        (image, "CommonPicture.Icon", "CommonPicture.Icon.Form.Child"),
        (image, "CommonPicture.Icon", "CommonPicture."),
    ] {
        let mut malformed = names.clone();
        malformed.insert(invalid, id);
        assert!(
            encode_metadata_xml_with_resolver(&command, profile, &malformed).is_err(),
            "{invalid}"
        );
        assert!(
            encode_edt_mdo_with_resolver(&command, profile, &malformed).is_err(),
            "{invalid}"
        );
        assert!(
            decode_metadata_xml_with_resolver(
                xml.replace(name, invalid).as_bytes(),
                kind,
                profile,
                true,
                &malformed
            )
            .is_err(),
            "{invalid}"
        );
        assert!(
            decode_edt_mdo_with_resolver(
                edt.replace(name, invalid).as_bytes(),
                kind,
                profile,
                &malformed
            )
            .is_err(),
            "{invalid}"
        );
    }
    Ok(())
}
