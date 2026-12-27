use ibcmd_module_blob::{deflate_raw, inflate_raw};

use super::descriptor_patch::{
    compile_common_module_descriptor_blob, compile_or_patch_descriptor_blob,
};

fn compact(text: &str) -> String {
    text.chars()
        .filter(|ch| !matches!(ch, '\r' | '\n'))
        .collect()
}

#[test]
fn compiles_common_module_and_preserves_adopted_header_tail() {
    check_common_module_patch("2.20", "3", "", "", "");
}

#[test]
fn common_module_patch_preserves_v4_manual_checks_and_missing_action() {
    let tail = ",1,bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb,2";
    check_common_module_patch("2.22", "4", tail, "", tail);
    check_common_module_patch(
        "2.22",
        "4",
        tail,
        "<ObjectBelonging>Adopted</ObjectBelonging>
         <ActionOnConfigurationObjectMissing>Auto</ActionOnConfigurationObjectMissing>",
        ",1,bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb,3",
    );
}

#[test]
fn common_module_patch_rejects_lossy_v4_downgrade() {
    for version in ["2.20", "2.21"] {
        for tail in [",1,bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb,3", ",0,2"] {
            let err = common_module_patch(version, "4", tail, "").unwrap_err();
            assert!(err.to_string().contains("cannot preserve"), "{err:#}");
        }
        let packed = common_module_patch(version, "4", ",0,3", "").unwrap();
        let row = String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap();
        assert!(compact(&row).contains("{12,{3,"));
        assert!(row.contains(&format!("{ADOPTED_TAIL}}}")));
    }
}

const ADOPTED_TAIL: &str = "1,0,99999999-9999-4999-8999-999999999999,0";

fn common_module_patch(
    version: &str,
    revision: &str,
    tail: &str,
    properties: &str,
) -> anyhow::Result<ibcmd_metadata_blob::PackedCommonModuleMetadataBlob> {
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        format!(
            "{{1,\n{{12,\n{{{revision},\n{{1,0,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa}},\"OldName\",\n{{1,\"ru\",\"Old synonym\"}},\"Old comment\",{ADOPTED_TAIL}{tail}}},0,1,0,0,0,0,0,1}},0}}"
        )
        .as_bytes(),
    );
    let base_blob = deflate_raw(&active).unwrap();
    let xml = format!(
        r#"
<MetaDataObject version="{version}" xmlns:v8="urn:v8">
  <CommonModule uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties>
      {properties}
      <Name>NewName</Name>
      <Synonym>
        <v8:item>
          <v8:lang>ru</v8:lang>
          <v8:content>New &quot;quoted&quot; synonym</v8:content>
        </v8:item>
        <v8:item>
          <v8:lang>en</v8:lang>
          <v8:content>English</v8:content>
        </v8:item>
      </Synonym>
      <Comment>New comment</Comment>
      <Global>true</Global>
      <ClientManagedApplication>false</ClientManagedApplication>
      <Server>true</Server>
      <ExternalConnection>true</ExternalConnection>
      <ClientOrdinaryApplication>false</ClientOrdinaryApplication>
      <ServerCall>false</ServerCall>
      <Privileged>true</Privileged>
      <ReturnValuesReuse>DuringSession</ReturnValuesReuse>
    </Properties>
  </CommonModule>
</MetaDataObject>
"#
    );

    compile_common_module_descriptor_blob(&base_blob, xml.as_bytes())
}

fn check_common_module_patch(
    version: &str,
    revision: &str,
    tail: &str,
    properties: &str,
    expected_tail: &str,
) {
    let packed = common_module_patch(version, revision, tail, properties).unwrap();
    let inflated = String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap();

    assert_eq!(
        packed.properties.synonyms[0].content,
        "New \"quoted\" synonym"
    );
    assert!(inflated.as_bytes().starts_with(b"\xEF\xBB\xBF"));
    assert!(inflated.contains("\"NewName\""));
    assert!(inflated.contains("{2,\"ru\",\"New \"\"quoted\"\" synonym\",\"en\",\"English\"}"));
    assert!(inflated.contains("\"New comment\""));
    assert!(compact(&inflated).contains(&format!("{{12,{{{revision},")));
    assert!(
        inflated.contains(&format!("{ADOPTED_TAIL}{expected_tail}}}")),
        "{inflated}"
    );
    assert!(inflated.contains(",0,1,1,1,1,0,2,0}"), "{inflated}");
}

#[test]
fn compiles_constant_sparse_type_and_use_standard_commands() {
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        br#"{1,
{16,
{27,
{2,
{3,
{1,0,cccccccc-cccc-4ccc-cccc-cccccccccccc},"OldName",
{1,"ru","Old synonym"},"Old comment",0,0,00000000-0000-0000-0000-000000000000,0},
{"Pattern",{"B"}}
},0,{0},{0},0,"",0,{"U"},{"U"},0,00000000-0000-0000-0000-000000000000,2,0,{5006,0},{3,0,0},{0,0},0,{0},{"S",""},0,0,0},
aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,dddddddd-dddd-4ddd-dddd-dddddddddddd,eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee,1,0,{0},{0},00000000-0000-0000-0000-000000000000,0,0,ffffffff-ffff-4fff-ffff-ffffffffffff,99999999-9999-4999-9999-999999999999,0,0},0}"#,
    );
    let base_blob = deflate_raw(&active).unwrap();
    let xml = br#"
<MetaDataObject xmlns:v8="urn:v8">
  <Constant uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">
    <Properties>
      <Name>NewConstant</Name>
      <Synonym>
        <v8:item>
          <v8:lang>ru</v8:lang>
          <v8:content>New synonym</v8:content>
        </v8:item>
      </Synonym>
      <Comment>New comment</Comment>
      <Type>
        <v8:Type>xs:string</v8:Type>
        <v8:StringQualifiers>
          <v8:Length>50</v8:Length>
          <v8:AllowedLength>Variable</v8:AllowedLength>
        </v8:StringQualifiers>
      </Type>
      <UseStandardCommands>true</UseStandardCommands>
    </Properties>
  </Constant>
</MetaDataObject>
"#;

    let packed = compile_or_patch_descriptor_blob(&base_blob, xml, None).unwrap();
    let inflated = compact(&String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap());
    assert_eq!(packed.properties.kind, "Constant");
    assert!(inflated.contains("\"NewConstant\""), "{inflated}");
    assert!(
        inflated.contains("{\"Pattern\",{\"S\",50,1}}"),
        "{inflated}"
    );
    assert!(inflated.contains(",1,1,{0},{0},"), "{inflated}");

    // The legacy sparse Type/UseStandardCommands edit works without a
    // declared version. It must not opt other fields into a profile.
    let field = "UpdateDataHistoryImmediatelyAfterWrite";
    let edited = std::str::from_utf8(xml).unwrap().replace(
        "</Properties>",
        &format!("<{field}>true</{field}></Properties>"),
    );
    for version in ["", " version=\"2.22\""] {
        let input = edited.replace("<MetaDataObject ", &format!("<MetaDataObject{version} "));
        let error = compile_or_patch_descriptor_blob(&base_blob, input.as_bytes(), None)
            .expect_err("unconfirmed scalar profile");
        assert!(format!("{error:#}").contains(field));
    }
}

#[test]
fn compiles_common_command_std_picture_references() {
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        br#"{1,
{2,
{1,
{2,dddddddd-dddd-4ddd-dddd-dddddddddddd,078a6af8-d22c-4248-9c33-7e90075a3d2c},
{9,
{4,0,{0},"",-1,-1,1,0,""},3,
{0},1,
{0,0,0},0,
{1,77ea1b8f-dd79-4717-9dba-5628e7f348cf},
{"Pattern"},
{3,
{1,0,dddddddd-dddd-4ddd-dddd-dddddddddddd},"OldCommand",
{1,"ru","Old synonym"},"",0,0,00000000-0000-0000-0000-000000000000,0},0,0,0}
}
},0}"#,
    );
    let base_blob = deflate_raw(&active).unwrap();
    let xml = r#"
<MetaDataObject xmlns:v8="urn:v8" xmlns:xr="urn:xr">
  <CommonCommand uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties>
      <Name>NewCommand</Name>
      <Synonym/>
      <Comment/>
      <Group>FormCommandBarImportant</Group>
      <Representation>Picture</Representation>
      <ToolTip/>
      <Picture>
        <xr:Ref>StdPicture.User</xr:Ref>
        <xr:LoadTransparent>false</xr:LoadTransparent>
      </Picture>
      <Shortcut/>
      <IncludeHelpInContents>false</IncludeHelpInContents>
      <CommandParameterType/>
      <ParameterUseMode>Single</ParameterUseMode>
      <ModifiesData>false</ModifiesData>
      <OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>
    </Properties>
  </CommonCommand>
</MetaDataObject>
"#;

    let packed = compile_or_patch_descriptor_blob(&base_blob, xml.as_bytes(), None).unwrap();
    let inflated = compact(&String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap());
    assert!(
        inflated.contains("{4,1,{0,6ff3ddbd-56e3-4ddf-a5bf-048c1e2dfb2f},\"\",-1,-1,0,0,\"\"}"),
        "{inflated}"
    );
    assert!(!inflated.contains("StdPicture.User"));
}

#[test]
fn compiles_command_group_std_picture_and_categories() {
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        br#"{1,
{3,
{4,0,{0},"",-1,-1,1,0,""},1,3,
{0},
{0},
{3,
{1,0,dddddddd-dddd-4ddd-dddd-dddddddddddd},"OldGroup",
{1,"ru","Old synonym"},"Old comment",0,0,00000000-0000-0000-0000-000000000000,0}
},0}"#,
    );
    let base_blob = deflate_raw(&active).unwrap();
    let xml = r#"
<MetaDataObject xmlns:v8="urn:v8" xmlns:xr="urn:xr">
  <CommandGroup uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties>
      <Name>NewGroup</Name>
      <Synonym/>
      <Comment/>
      <Representation>Picture</Representation>
      <ToolTip/>
      <Picture>
        <xr:Ref>StdPicture.InformationRegister</xr:Ref>
        <xr:LoadTransparent>true</xr:LoadTransparent>
      </Picture>
      <Category>NavigationPanel</Category>
    </Properties>
  </CommandGroup>
</MetaDataObject>
"#;

    let packed = compile_or_patch_descriptor_blob(&base_blob, xml.as_bytes(), None).unwrap();
    let inflated = compact(&String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap());
    assert!(
        inflated.contains("{4,1,{0,5b87ad1b-d8cc-43c1-b5c4-dc43613c518c},\"\",-1,-1,1,0,\"\"}"),
        "{inflated}"
    );
    assert!(!inflated.contains("StdPicture.InformationRegister"));
}

#[test]
fn descriptor_context_cache_has_no_strong_reference_cycle() {
    use std::path::PathBuf;
    use std::sync::Arc;

    use crate::metadata_model::DescriptorContext;
    use ibcmd_metadata_blob::MetadataSourceContext;

    let source = MetadataSourceContext::new(PathBuf::from("nonexistent-descriptor-cache-root"));
    let weak = {
        let cached = source
            .cached_descriptor_context(|| DescriptorContext::from_source_context(&source, "2.20"))
            .unwrap();
        Arc::downgrade(&cached)
    };
    assert!(weak.upgrade().is_some());
    drop(source);
    assert!(
        weak.upgrade().is_none(),
        "cached DescriptorContext must drop once MetadataSourceContext is dropped"
    );
}

#[test]
fn common_command_preserves_base_picture_and_parameter_type_when_xml_empty() {
    let base_picture = r#"{4,1,{0,6ff3ddbd-56e3-4ddf-a5bf-048c1e2dfb2f},"",-1,-1,0,0,""}"#;
    let base_param = r##"{"Pattern",{"#",cccccccc-cccc-4ccc-cccc-cccccccccccc}}"##;
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        format!(
            "{{1,\n{{2,\n{{1,\n{{2,dddddddd-dddd-4ddd-dddd-dddddddddddd,078a6af8-d22c-4248-9c33-7e90075a3d2c}},\n{{9,\n{base_picture},3,\n{{0}},1,\n{{0,0,0}},0,\n{{1,77ea1b8f-dd79-4717-9dba-5628e7f348cf}},\n{base_param},\n{{3,\n{{1,0,dddddddd-dddd-4ddd-dddd-dddddddddddd}},\"OldCommand\",\n{{1,\"ru\",\"Old synonym\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0}}\n}}\n}},0}}"
        )
        .as_bytes(),
    );
    let base_blob = deflate_raw(&active).unwrap();
    let xml = r#"
<MetaDataObject xmlns:v8="urn:v8" xmlns:xr="urn:xr">
  <CommonCommand uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <Properties>
      <Name>RenamedCommand</Name>
      <Synonym/>
      <Comment/>
      <Group>FormCommandBarImportant</Group>
      <Representation>Picture</Representation>
      <ToolTip/>
      <Picture/>
      <Shortcut/>
      <IncludeHelpInContents>false</IncludeHelpInContents>
      <CommandParameterType/>
      <ParameterUseMode>Single</ParameterUseMode>
      <ModifiesData>false</ModifiesData>
      <OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>
    </Properties>
  </CommonCommand>
</MetaDataObject>
"#;

    let packed = compile_or_patch_descriptor_blob(&base_blob, xml.as_bytes(), None).unwrap();
    let inflated = compact(&String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap());
    assert!(inflated.contains("\"RenamedCommand\""), "{inflated}");
    assert!(inflated.contains(base_picture), "{inflated}");
    assert!(inflated.contains(base_param), "{inflated}");
}

#[test]
fn defined_type_retains_active_generated_ids_when_xml_internal_info_omits_value_id() {
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        br#"{1,
{0,11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222,
{3,
{1,0,dddddddd-dddd-4ddd-dddd-dddddddddddd},"OldType",
{1,"ru","Old synonym"},"",0,0,00000000-0000-0000-0000-000000000000,0},
{"Pattern",{"S",10,1}}
},0}"#,
    );
    let base_blob = deflate_raw(&active).unwrap();
    let xml = br#"
<MetaDataObject xmlns:v8="urn:v8" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable">
  <DefinedType uuid="dddddddd-dddd-4ddd-dddd-dddddddddddd">
    <InternalInfo>
      <xr:GeneratedType name="DefinedType.NewType" category="DefinedType">
        <xr:TypeId>11111111-1111-4111-8111-111111111111</xr:TypeId>
      </xr:GeneratedType>
    </InternalInfo>
    <Properties>
      <Name>NewType</Name>
      <Synonym/>
      <Comment/>
      <Type>
        <v8:Type>xs:boolean</v8:Type>
      </Type>
    </Properties>
  </DefinedType>
</MetaDataObject>
"#;

    let packed = compile_or_patch_descriptor_blob(&base_blob, xml, None).unwrap();
    let inflated = compact(&String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap());
    assert!(
        inflated
            .contains("11111111-1111-4111-8111-111111111111,22222222-2222-4222-8222-222222222222"),
        "{inflated}"
    );
    assert!(inflated.contains("{\"Pattern\",{\"B\"}}"), "{inflated}");
}

#[test]
fn constant_preserves_unrepresented_slot_11_and_handles_missing_type_by_adoption() {
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        br#"{1,
{16,
{27,
{2,
{3,
{1,0,cccccccc-cccc-4ccc-cccc-cccccccccccc},"OldName",
{1,"ru","Old synonym"},"Old comment",0,0,00000000-0000-0000-0000-000000000000,0},
{"Pattern",{"B"}}
},0,{0},{0},0,"",0,{"U"},{"U"},0,00000000-0000-0000-0000-000000000000,2,0,{5006,0},{3,0,0},{0,0},0,{0},{"S",""},0,0,0},
aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb,dddddddd-dddd-4ddd-dddd-dddddddddddd,eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee,1,0,{0},{0},00000000-0000-0000-0000-000000000000,1,0,ffffffff-ffff-4fff-ffff-ffffffffffff,99999999-9999-4999-9999-999999999999,0,0},0}"#,
    );
    let base_blob = deflate_raw(&active).unwrap();

    // Adopted constant without <Type> retains the active Boolean pattern and slot 11 == 1.
    let adopted_xml = br#"
<MetaDataObject xmlns:v8="urn:v8">
  <Constant uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">
    <Properties>
      <ObjectBelonging>Adopted</ObjectBelonging>
      <Name>AdoptedConstant</Name>
      <Synonym/>
      <Comment/>
    </Properties>
  </Constant>
</MetaDataObject>
"#;
    let packed = compile_or_patch_descriptor_blob(&base_blob, adopted_xml, None).unwrap();
    let inflated = compact(&String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap());
    assert!(inflated.contains("\"AdoptedConstant\""), "{inflated}");
    assert!(inflated.contains("{\"Pattern\",{\"B\"}}"), "{inflated}");
    assert!(
        inflated.contains("00000000-0000-0000-0000-000000000000,1,0,ffffffff"),
        "slot 11 must be preserved: {inflated}"
    );

    // Non-adopted constant missing <Type> is rejected fail-closed.
    let own_missing_type = br#"
<MetaDataObject xmlns:v8="urn:v8">
  <Constant uuid="cccccccc-cccc-4ccc-cccc-cccccccccccc">
    <Properties>
      <Name>MissingTypeConstant</Name>
      <Synonym/>
      <Comment/>
    </Properties>
  </Constant>
</MetaDataObject>
"#;
    assert!(compile_or_patch_descriptor_blob(&base_blob, own_missing_type, None).is_err());
}
