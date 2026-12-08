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
    let adopted_tail = "1,0,99999999-9999-4999-8999-999999999999,0";
    let mut active = b"\xEF\xBB\xBF".to_vec();
    active.extend_from_slice(
        format!(
            "{{1,\n{{12,\n{{3,\n{{1,0,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa}},\"OldName\",\n{{1,\"ru\",\"Old synonym\"}},\"Old comment\",{adopted_tail}}},0,1,0,0,0,0,0,1}},0}}"
        )
        .as_bytes(),
    );
    let base_blob = deflate_raw(&active).unwrap();
    let xml = br#"
<MetaDataObject xmlns:v8="urn:v8">
  <CommonModule uuid="aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa">
    <Properties>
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
"#;

    let packed = compile_common_module_descriptor_blob(&base_blob, xml).unwrap();
    let inflated = String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap();

    assert_eq!(
        packed.properties.synonyms[0].content,
        "New \"quoted\" synonym"
    );
    assert!(inflated.as_bytes().starts_with(b"\xEF\xBB\xBF"));
    assert!(inflated.contains("\"NewName\""));
    assert!(inflated.contains("{2,\"ru\",\"New \"\"quoted\"\" synonym\",\"en\",\"English\"}"));
    assert!(inflated.contains("\"New comment\""));
    assert!(inflated.contains(adopted_tail), "{inflated}");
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
