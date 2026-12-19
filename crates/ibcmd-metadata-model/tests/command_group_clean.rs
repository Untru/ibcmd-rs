//! `CommandGroup` schema inheritance, historical-record reader and codecs.

use ibcmd_format_schema::command_group as layout;
use ibcmd_format_schema::md_object::{
    F_COMMENT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass, class_schema,
};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, ValueKind};
use ibcmd_ir::brace_codec::{decode_command_group_row, encode_command_group_row};
use ibcmd_ir::ir::{IrObject, IrValue, MapResolver, PictureIr};
use ibcmd_metadata_model::metadata_model::brace::{parse_row, serialize_row};
use ibcmd_metadata_model::metadata_model::export::{
    ExportContext, NameIndex, export_descriptor, object_names,
};
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};

const U: &str = "11111111-2222-4333-8444-555555555555";
const NIL: &str = "00000000-0000-0000-0000-000000000000";
const P1: &str = "9595ddd6-e72c-47ad-a156-672db811628c";
const PICTURE_UUID: &str = "5b87ad1b-d8cc-43c1-b5c4-dc43613c518c";

fn header(revision: &str) -> String {
    match revision {
        "V0" => format!("{{0,{{0,0,{U}}},\"Группа\",{{0}},\"\"}}"),
        "V1" => format!("{{1,{{0,0,{U}}},\"Группа\",{{0}},\"\",0,1,{P1},3}}"),
        "V2" => format!("{{2,{{1,0,{U}}},\"Группа\",{{0}},\"\",0,0,{NIL}}}"),
        "V3" => format!("{{3,{{1,0,{U}}},\"Группа\",{{0}},\"\",0,0,{NIL},0}}"),
        other => panic!("bad header revision {other}"),
    }
}

fn picture(revision: &str) -> String {
    match revision {
        "3" => "{3,0,{0},\"\",-1,-1,1,0}".to_owned(),
        "4" => "{4,0,{0},\"\",-1,-1,1,0,\"\"}".to_owned(),
        other => panic!("bad picture revision {other}"),
    }
}

fn row(picture_rev: &str, category: i64, representation: i64, header_rev: &str) -> String {
    format!(
        "{{1,{{3,{},{category},{representation},{{1,\"ru\",\"Подсказка\"}},{{0}},{}}},0}}",
        picture(picture_rev),
        header(header_rev)
    )
}

#[test]
fn command_group_class_inherits_md_object_and_has_xml_edt_order() {
    let group_schema = class_schema(MdClass::CommandGroup).expect("CommandGroup class");
    assert_eq!(group_schema.parents, &[MdClass::MdObject]);
    assert_eq!(group_schema.fields.len(), 4);
    assert!(!group_schema.is_abstract);
    assert!(group_schema.header.is_none());
    assert_eq!(group_schema.transient.len(), 1);
    assert_eq!(group_schema.transient[0].edt_tag, "suppressObject");
    assert_eq!(
        group_schema.transient[0].property_id,
        Some("6d594db8-9d53-418f-88ba-606d022becab")
    );
    assert!(layout::BASE.fields.is_empty());
    assert_eq!(layout::RECORD_REVISION_TAG, "3");

    let schema = ResolvedSchema::resolve(ObjectKind::CommandGroup, ProfileId::V8_3_27);
    for id in [
        F_NAME,
        F_SYNONYM,
        F_COMMENT,
        F_OBJECT_BELONGING,
        layout::F_REPRESENTATION,
        layout::F_TOOLTIP,
        layout::F_PICTURE,
        layout::F_CATEGORY,
    ] {
        assert!(schema.field(id).is_some(), "missing field {}", id.0);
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
            "Representation",
            "ToolTip",
            "Picture",
            "Category",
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
            "representation",
            "toolTip",
            "picture",
            "category",
        ]
    );
    assert_eq!(
        schema.field(layout::F_REPRESENTATION).unwrap().value_kind,
        ValueKind::Enum(&layout::REPRESENTATION_VALUES)
    );
    assert_eq!(
        schema.field(layout::F_CATEGORY).unwrap().value_kind,
        ValueKind::Enum(&layout::COMMAND_GROUP_CATEGORY_VALUES)
    );
}

#[test]
fn reads_every_historical_header_and_picture_revision_and_writes_current() {
    let resolver = MapResolver::default();
    let cases = [("V0", "3"), ("V1", "4"), ("V2", "3"), ("V3", "4")];
    for (header_rev, picture_rev) in cases {
        let raw = parse_row(row(picture_rev, 4, 1, header_rev).as_bytes()).unwrap();
        let group = decode_command_group_row(&raw, ProfileId::V8_3_27, &resolver)
            .unwrap_or_else(|error| panic!("{header_rev}/{picture_rev}: {error:#}"));
        assert_eq!(group.uuid, U);
        assert_eq!(group.get(F_NAME), Some(&IrValue::Str("Группа".to_owned())));
        assert_eq!(
            group.get(layout::F_CATEGORY),
            Some(&IrValue::Enum(Some("ActionsPanel".to_owned())))
        );
        assert_eq!(
            group.get(layout::F_REPRESENTATION),
            Some(&IrValue::Enum(Some("Picture".to_owned())))
        );
        assert_eq!(
            group.get(layout::F_TOOLTIP),
            Some(&IrValue::Localized(vec![(
                "ru".to_owned(),
                "Подсказка".to_owned()
            )]))
        );
        assert_eq!(
            group.get(layout::F_PICTURE),
            Some(&IrValue::Picture(PictureIr::Empty))
        );
        let encoded = encode_command_group_row(&group, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            encoded,
            parse_row(row("4", 4, 1, "V3").as_bytes()).unwrap(),
            "canonical projection for {header_rev}/{picture_rev}"
        );

        let names = object_names("CommandGroup", &raw).unwrap();
        assert_eq!(names.full_name, "CommandGroup.Группа");
        assert_eq!(names.uuid, U);
        assert!(names.children.is_empty());
        assert!(names.types.is_empty());
    }
}

#[test]
fn historical_picture_with_a_reference_normalizes_to_revision_four() {
    let resolver = MapResolver::default();
    let old = format!(
        "{{1,{{3,{{3,1,{{0,{PICTURE_UUID}}},\"\",3,4,1,0}},4,1,{{0}},{{0}},{}}},0}}",
        header("V2")
    );
    let raw = parse_row(old.as_bytes()).unwrap();
    let group = decode_command_group_row(&raw, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(
        group.get(layout::F_PICTURE),
        Some(&IrValue::Picture(PictureIr::Ref {
            reference: "StdPicture.InformationRegister".to_owned(),
            load_transparent: true,
            pixel: Some((3, 4)),
        }))
    );
    let encoded = encode_command_group_row(&group, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(
        encoded,
        parse_row(
            format!(
                "{{1,{{3,{{4,1,{{0,{PICTURE_UUID}}},\"\",3,4,1,0,\"\"}},4,1,{{0}},{{0}},{}}},0}}",
                header("V3")
            )
            .as_bytes()
        )
        .unwrap()
    );
}

#[test]
fn all_categories_and_representations_roundtrip() {
    let resolver = MapResolver::default();
    let categories = [
        ("NavigationPanel", 1),
        ("FormNavigationPanel", 2),
        ("ActionsPanel", 4),
        ("FormCommandBar", 8),
    ];
    let representations = [
        ("Text", 0),
        ("Picture", 1),
        ("PictureAndText", 2),
        ("Auto", 3),
    ];
    for (category_name, category_code) in categories {
        for (representation_name, representation_code) in representations {
            let mut object = IrObject::new(ObjectKind::CommandGroup, U);
            object.set(F_NAME, IrValue::Str("Группа".to_owned()));
            object.set(F_SYNONYM, IrValue::Localized(vec![]));
            object.set(F_COMMENT, IrValue::Str(String::new()));
            object.set(
                layout::F_CATEGORY,
                IrValue::Enum(Some(category_name.to_owned())),
            );
            object.set(
                layout::F_REPRESENTATION,
                IrValue::Enum(Some(representation_name.to_owned())),
            );
            object.set(layout::F_TOOLTIP, IrValue::Localized(vec![]));
            object.set(layout::F_PICTURE, IrValue::Picture(PictureIr::Empty));

            let encoded = encode_command_group_row(&object, ProfileId::V8_3_27, &resolver).unwrap();
            let root = encoded.as_list().unwrap();
            let fields = root[1].as_list().unwrap();
            assert_eq!(fields[0].as_atom(), Some("3"));
            assert_eq!(
                fields[2].as_atom(),
                Some(category_code.to_string().as_str())
            );
            assert_eq!(
                fields[3].as_atom(),
                Some(representation_code.to_string().as_str())
            );
            assert_eq!(fields[5], parse_row("{0}".as_bytes()).unwrap());

            let decoded =
                decode_command_group_row(&encoded, ProfileId::V8_3_27, &resolver).unwrap();
            assert_eq!(
                decoded.get(layout::F_CATEGORY),
                Some(&IrValue::Enum(Some(category_name.to_owned())))
            );
            assert_eq!(
                decoded.get(layout::F_REPRESENTATION),
                Some(&IrValue::Enum(Some(representation_name.to_owned())))
            );
        }
    }
}

#[test]
fn all_fields_roundtrip_through_xml_edt_and_brace() {
    use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
    use ibcmd_ir::xml_codec::{
        decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver,
    };

    let resolver = MapResolver::default();
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.21">
  <CommandGroup uuid="{U}">
    <Properties>
      <Name>Группа</Name>
      <Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Группа команд</v8:content></v8:item><v8:item><v8:lang>en</v8:lang><v8:content>Command group</v8:content></v8:item></Synonym>
      <Comment>Комментарий</Comment>
      <Representation>PictureAndText</Representation>
      <ToolTip><v8:item><v8:lang>ru</v8:lang><v8:content>Подсказка</v8:content></v8:item></ToolTip>
      <Picture><xr:Ref>StdPicture.InformationRegister</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent><xr:TransparentPixel x="3" y="4"/></Picture>
      <Category>ActionsPanel</Category>
    </Properties>
  </CommandGroup>
</MetaDataObject>"#
    );
    let object = decode_metadata_xml_with_resolver(
        xml.as_bytes(),
        ObjectKind::CommandGroup,
        ProfileId::V8_5_1,
        true,
        &resolver,
    )
    .expect("decode CommandGroup XML 2.21");
    assert_eq!(
        object.get(layout::F_REPRESENTATION),
        Some(&IrValue::Enum(Some("PictureAndText".to_owned())))
    );
    assert_eq!(
        object.get(layout::F_CATEGORY),
        Some(&IrValue::Enum(Some("ActionsPanel".to_owned())))
    );
    assert_eq!(
        object.get(layout::F_TOOLTIP),
        Some(&IrValue::Localized(vec![(
            "ru".to_owned(),
            "Подсказка".to_owned()
        )]))
    );
    assert_eq!(
        object.get(layout::F_PICTURE),
        Some(&IrValue::Picture(PictureIr::Ref {
            reference: "StdPicture.InformationRegister".to_owned(),
            load_transparent: true,
            pixel: Some((3, 4)),
        }))
    );

    let rendered =
        encode_metadata_xml_with_resolver(&object, ProfileId::V8_5_1, &resolver).unwrap();
    assert!(rendered.contains("version=\"2.21\""));
    assert!(rendered.contains("<Representation>PictureAndText</Representation>"));
    assert!(rendered.contains("<ToolTip>"));
    assert!(rendered.contains("<xr:Ref>StdPicture.InformationRegister</xr:Ref>"));
    assert!(rendered.contains("<Category>ActionsPanel</Category>"));
    let from_xml = decode_metadata_xml_with_resolver(
        rendered.as_bytes(),
        ObjectKind::CommandGroup,
        ProfileId::V8_5_1,
        true,
        &resolver,
    )
    .unwrap();
    assert_eq!(from_xml.fields, object.fields);

    let row = encode_command_group_row(&object, ProfileId::V8_5_1, &resolver).unwrap();
    let from_row = decode_command_group_row(&row, ProfileId::V8_5_1, &resolver).unwrap();
    assert_eq!(from_row.uuid, object.uuid);
    assert_eq!(from_row.fields, object.fields);

    let edt = encode_edt_mdo_with_resolver(&object, ProfileId::V8_5_1, &resolver).unwrap();
    assert!(edt.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mdclass:CommandGroup"));
    assert!(edt.contains("<representation>PictureAndText</representation>"));
    assert!(edt.contains("<toolTip>"));
    assert!(edt.contains("<picture xsi:type=\"core:PictureRef\">"));
    assert!(edt.contains("<picture>StdPicture.InformationRegister</picture>"));
    assert!(edt.contains("<transparentPixel x=\"3\" y=\"4\"/>"));
    assert!(edt.contains("<category>ActionsPanel</category>"));
    let from_edt = decode_edt_mdo_with_resolver(
        edt.as_bytes(),
        ObjectKind::CommandGroup,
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

const COMMAND_GROUP_2_20: &[u8] = include_bytes!(
    "../../../tests/fixtures/1c-fixtures/coverage/8.3.27.2214/combined/native/CommandGroups/CovCategory_ActionsPanel.xml"
);
const COMMAND_GROUP_2_21: &[u8] = include_bytes!(
    "../../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/CommandGroups/CovToolTip_Cov.xml"
);

#[test]
fn compiled_and_exported_fixture_bytes_are_identical() {
    for (version, fixture, expected_name, expected_uuid) in [
        (
            "2.20",
            COMMAND_GROUP_2_20,
            "CommandGroup.CovCategory_ActionsPanel",
            "94ff2e64-5f34-5c75-858c-d9ec1fdfabac",
        ),
        (
            "2.21",
            COMMAND_GROUP_2_21,
            "CommandGroup.CovToolTip_Cov",
            "2b58d2a3-3e17-5d83-8a62-5c05f527373d",
        ),
    ] {
        let context = DescriptorContext::standalone(version);
        let compiled = compile_descriptor(
            "CommandGroup",
            std::path::Path::new("CommandGroups/Group.xml"),
            fixture,
            &context,
        )
        .expect("compile CommandGroup through IR");
        let tree = parse_row(&compiled).expect("compiled row");
        let root = tree.as_list().expect("row list");
        assert_eq!(root.len(), 3);
        assert_eq!(root[0].as_atom(), Some("1"));
        let fields = root[1].as_list().expect("record");
        assert_eq!(fields.len(), 7);
        assert_eq!(fields[0].as_atom(), Some("3"));
        assert_eq!(fields[1].as_list().unwrap()[0].as_atom(), Some("4"));
        assert_eq!(fields[6].as_list().unwrap()[0].as_atom(), Some("3"));

        let names = object_names("CommandGroup", &tree).expect("CommandGroup names through IR");
        assert_eq!(names.full_name, expected_name);
        assert_eq!(names.uuid, expected_uuid);
        assert!(names.children.is_empty());

        let export_context = ExportContext {
            names: NameIndex::default(),
            version: version.to_owned(),
            compat: Compat(8, 3, 27),
        };
        let exported =
            export_descriptor("CommandGroup", &compiled, &export_context).expect("export");
        assert_eq!(
            exported.as_bytes(),
            fixture,
            "exported fixture {expected_name} differs"
        );
    }
}

#[test]
fn old_rows_export_to_the_same_xml_as_current_rows() {
    let current = parse_row(row("4", 4, 1, "V3").as_bytes()).unwrap();
    let current = serialize_row(&current);
    let context = ExportContext {
        names: NameIndex::default(),
        version: "2.20".to_owned(),
        compat: Compat(8, 3, 27),
    };
    let expected = export_descriptor("CommandGroup", &current, &context).unwrap();
    assert!(expected.contains("<Name>Группа</Name>"));
    assert!(expected.contains("<Representation>Picture</Representation>"));
    assert!(expected.contains("<Category>ActionsPanel</Category>"));
    assert!(expected.contains("<Picture/>"));
    for (header_rev, picture_rev) in [("V0", "3"), ("V1", "4"), ("V2", "3"), ("V3", "4")] {
        let old = serialize_row(&parse_row(row(picture_rev, 4, 1, header_rev).as_bytes()).unwrap());
        assert_eq!(
            export_descriptor("CommandGroup", &old, &context).unwrap(),
            expected,
            "{header_rev}/{picture_rev}"
        );
    }
}
