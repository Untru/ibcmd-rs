//! The tests of `role_rights_writer` (in `ibcmd-metadata-blob`) that read
//! the rights back through the root's exporter, or pack them through
//! `module_blob`'s base-free packer in a test scratch directory.

#[cfg(test)]
mod tests {
    use crate::compiler::bodies::role_rights_writer::*;
    use ibcmd_schema::configuration_rights::CONFIGURATION_MODE_RIGHT_NAMES;

    struct Fixed;

    impl RoleRightsSource for Fixed {
        fn metadata_object_uuid(&self, reference: &str) -> Result<String, String> {
            match reference {
                "Catalog.A" => Ok("aaaaaaaa-0000-4000-8000-000000000001".to_string()),
                "Catalog.A.Attribute.B" => Ok("bbbbbbbb-0000-4000-8000-000000000002".to_string()),
                "Configuration.C" => Ok("cccccccc-0000-4000-8000-000000000003".to_string()),
                _ => Err(reference.to_string()),
            }
        }

        fn declared_field_uuid(&self, _: &str, _: &str) -> Result<Option<String>, String> {
            Ok(None)
        }
    }

    #[test]
    fn configuration_role_round_trips_222_defaults_and_overrides() {
        let _export = crate::test_scratch::extension_export_lock();
        for flag in [false, true] {
            let xml = format!(
                r#"<Rights version="2.22"><setForNewObjects>{flag}</setForNewObjects>
                <object><name>Configuration.C</name>
                <right><name>Administration</name><value>{}</value></right>
                <right><name>Debug</name><value>{}</value></right>
                </object></Rights>"#,
                !flag, !flag
            );
            let row = write_role_rights(xml.as_bytes(), &Fixed).unwrap();
            let blob = crate::module_blob::deflate_raw(&row.plain).unwrap();
            let exported = ibcmd_dump::mssql_dump::role_rights::read_role_rights_for_profile(
                &blob,
                &row.object_refs,
                &row.field_refs,
                &Fixed,
                row.profile,
            )
            .unwrap();
            assert!(exported.contains(r#"version="2.22""#));
            assert!(!exported.contains("MainConfigurationChange"));
            assert!(exported.contains("Debug"));
            assert!(source_input_matches(xml.as_bytes(), exported.as_bytes(), &Fixed).unwrap());
        }
    }

    #[test]
    fn mixed_standard_restriction_fields_pack_without_a_readback_change() {
        use crate::module_blob::{MetadataSourceContext, pack_role_rights_blob_base_free};
        use ibcmd_dump::mssql_dump::role_rights_xml_from_blob;
        use std::collections::{BTreeMap, HashMap};
        use std::sync::Arc;

        // The readback decodes with the process-wide extension-export state.
        let _export = crate::test_scratch::extension_export_lock();

        let id = "11111111-1111-4111-8111-111111111111";
        let read = ibcmd_1c_vocab::role_right_uuid("Read").unwrap();
        let block = r#"{1,"WHERE FALSE",2,"Ref",{{0},{-2}}}"#;
        let table = format!("{{1,1,{read},1,1,{{{read},{{1,{block}}}}}}}");
        let plain = format!(
            "\u{feff}{{10,{{1,{{{{1,{id},0,0}},{table}}}}},{{0}},4294967295,1,0,4294967295}}"
        );
        let blob = ibcmd_module_blob::deflate_raw(plain.as_bytes()).unwrap();
        let objects = BTreeMap::from([(id.to_owned(), "Document.Test".to_owned())]);
        let xml = role_rights_xml_from_blob(&blob, &objects, &BTreeMap::new()).unwrap();
        let root = std::path::PathBuf::from("source");
        let descriptor = format!(
            r#"<MetaDataObject><Document uuid="{id}"><Properties><Name>Test</Name></Properties></Document></MetaDataObject>"#
        );
        let files = HashMap::from([(
            root.join("Documents/Test.xml"),
            Arc::new(descriptor.into_bytes()),
        )]);
        let source = MetadataSourceContext::with_preloaded(root, Arc::new(files));
        // The packer checks the complete document after writing it.
        pack_role_rights_blob_base_free(xml.as_bytes(), &source).unwrap();
    }

    #[test]
    fn adopted_standard_attribute_rights_keep_grants_against_attribute_default() {
        use crate::module_blob::{
            MetadataSourceContext, inflate_raw, pack_role_rights_blob_base_free,
        };
        // The readback decodes with the process-wide extension-export state.
        let _export = crate::test_scratch::extension_export_lock();
        let temp =
            std::env::temp_dir().join(format!("ibcmd-adopted-rights-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::create_dir(temp.as_path().join("Catalogs")).unwrap();
        std::fs::write(
            temp.as_path().join("Catalogs/A.xml"),
            br#"<MetaDataObject>
          <Catalog uuid="aaaaaaaa-0000-4000-8000-000000000001"><Properties>
            <ObjectBelonging>Adopted</ObjectBelonging><Name>A</Name></Properties>
            <ChildObjects><Attribute uuid="bbbbbbbb-0000-4000-8000-000000000002"><Properties>
              <Name>B</Name></Properties></Attribute></ChildObjects>
          </Catalog></MetaDataObject>"#,
        )
        .unwrap();
        let xml = br#"<Rights><setForNewObjects>false</setForNewObjects>
          <setForAttributesByDefault>true</setForAttributesByDefault>
          <independentRightsOfChildObjects>false</independentRightsOfChildObjects>
          <object><name>Catalog.A.StandardAttribute.Code</name>
            <right><name>View</name><value>true</value></right>
            <right><name>Edit</name><value>true</value></right></object>
          <object><name>Catalog.A.StandardAttribute.Description</name>
            <right><name>Edit</name><value>false</value></right></object>
          <object><name>Catalog.A.Attribute.B</name>
            <right><name>View</name><value>false</value></right>
            <right><name>Edit</name><value>true</value></right></object></Rights>"#;
        let source = SourceTreeRoleRightsSource::new(temp.as_path());
        assert!(source.is_adopted_object("Catalog.A").unwrap());
        assert!(
            source
                .is_adopted_object("Catalog.A.StandardAttribute.Code")
                .unwrap()
        );
        assert!(!source.is_adopted_object("Catalog.A.Attribute.B").unwrap());
        let context = MetadataSourceContext::new(temp.as_path().to_path_buf());
        // The packer itself reads the written row back and compares the full
        // rights document. Losing the adopted marker used to drop both grants.
        let packed = pack_role_rights_blob_base_free(xml, &context).unwrap();
        let text = String::from_utf8(inflate_raw(&packed.blob).unwrap()).unwrap();
        assert!(text.contains(",3}"), "{text}");
        let edit_right = ibcmd_1c_vocab::role_right_uuid("Edit").unwrap();
        assert!(text.contains(&format!(",{edit_right},-1")), "{text}");
        assert!(
            text.contains("{1,bbbbbbbb-0000-4000-8000-000000000002,0,1}"),
            "{text}"
        );
        let written = write_role_rights(xml, &source).unwrap();
        let out = ibcmd_dump::mssql_dump::role_rights_xml_from_blob_with_source(
            &packed.blob,
            &written.object_refs,
            &written.field_refs,
            &source,
        )
        .unwrap();
        assert!(!out.contains("Catalog.A.StandardAttribute.Description"));
        assert!(out.contains("Catalog.A.Attribute.B"));
        assert!(source_input_matches(xml, out.as_bytes(), &source).unwrap());
        let default_false = String::from_utf8_lossy(xml).replace(
            "<setForAttributesByDefault>true</setForAttributesByDefault>",
            "<setForAttributesByDefault>false</setForAttributesByDefault>",
        );
        let written = write_role_rights(default_false.as_bytes(), &source).unwrap();
        let blob = crate::module_blob::deflate_raw(&written.plain).unwrap();
        let false_default_export = ibcmd_dump::mssql_dump::role_rights_xml_from_blob_with_source(
            &blob,
            &written.object_refs,
            &written.field_refs,
            &source,
        )
        .unwrap();
        let parsed = parse_rights_xml(false_default_export.as_bytes()).unwrap();
        let owned = parsed
            .objects
            .iter()
            .find(|object| object.name == "Catalog.A.Attribute.B")
            .unwrap();
        assert_eq!(owned.rights.len(), 1);
        assert_eq!(owned.rights[0].name, "Edit");
        assert!(owned.rights[0].value);
        let edited = String::from_utf8_lossy(xml).replace(
            "<name>Edit</name><value>false</value>",
            "<name>Edit</name><value>true</value>",
        );
        assert!(!source_input_matches(edited.as_bytes(), out.as_bytes(), &source).unwrap());
        assert!(temp.starts_with(std::env::temp_dir()));
    }

    #[test]
    fn role_membership_changes_include_main_configuration_objects() -> anyhow::Result<()> {
        use crate::module_blob::{
            MetadataSourceContext, inflate_raw, pack_role_rights_blob_base_free,
        };
        use std::collections::HashMap;
        use std::sync::Arc;

        // The readback decodes with the process-wide extension-export state.
        let _export = crate::test_scratch::extension_export_lock();
        let root = std::env::temp_dir().join(format!("ibcmd-rights-{}", uuid::Uuid::new_v4()));
        let catalog = root.join("Catalogs/Owned.xml");
        let owned_id = "aaaaaaaa-0000-4000-8000-000000000001";
        let field_id = "aaaaaaaa-0000-4000-8000-000000000002";
        let owned = format!(
            r#"<MetaDataObject><Catalog uuid="{owned_id}"><Properties><Name>Owned</Name></Properties>
              <ChildObjects><Attribute uuid="{field_id}"><Properties><Name>Scope</Name></Properties>
              </Attribute></ChildObjects></Catalog></MetaDataObject>"#
        );
        let mut source = MetadataSourceContext::with_preloaded(
            root.clone(),
            Arc::new(HashMap::from([(catalog, Arc::new(owned.into_bytes()))])),
        );
        let objects = (1..=45)
            .map(|index| {
                (
                    format!("Document.Main{index}"),
                    format!("{index:08x}-0000-4000-8000-000000000001"),
                )
            })
            .collect::<HashMap<_, _>>();
        let role = |count| {
            let main_objects = (1..=count)
                .rev()
                .map(|index| format!(
                    "<object><name>Document.Main{index}</name><right><name>Read</name><value>true</value></right></object>"
                ))
                .collect::<String>();
            format!(
                "<Rights><setForNewObjects>true</setForNewObjects><setForAttributesByDefault>false</setForAttributesByDefault>
                 <independentRightsOfChildObjects>false</independentRightsOfChildObjects>{main_objects}
                 <object><name>Catalog.Owned</name>
                   <right><name>Read</name><value>true</value><restrictionByCondition>
                     <condition>#Scope</condition><field>Scope</field>
                   </restrictionByCondition></right>
                   <right><name>Update</name><value>false</value></right>
                 </object><restrictionTemplate><name>Scope</name><condition>TRUE</condition></restrictionTemplate></Rights>"
            )
        };
        assert!(pack_role_rights_blob_base_free(role(43).as_bytes(), &source).is_err());
        source.set_external_references(HashMap::new(), objects.clone());
        for count in [43, 45, 43] {
            let xml = role(count);
            let written = write_role_rights(xml.as_bytes(), source.role_rights_source())?;
            let blob = crate::module_blob::deflate_raw(&written.plain)?;
            let text = String::from_utf8(inflate_raw(&blob)?)?;
            for index in [43, 44, 45] {
                let id = &objects[&format!("Document.Main{index}")];
                assert_eq!(text.contains(&format!("{{1,{id},0,3}}")), index <= count);
            }
            let readback = crate::mssql_dump::role_rights_xml_from_blob(
                &blob,
                &written.object_refs,
                &written.field_refs,
            )
            .unwrap();
            assert_eq!(
                parse_rights_xml(readback.as_bytes())?.objects.len(),
                count + 1
            );
            let got = parse_rights_xml(readback.as_bytes())?;
            let want = parse_rights_xml(xml.as_bytes())?;
            assert_eq!(got.templates, want.templates);
            assert_eq!(
                got.objects
                    .iter()
                    .find(|object| object.name == "Catalog.Owned"),
                want.objects
                    .iter()
                    .find(|object| object.name == "Catalog.Owned")
            );
            pack_role_rights_blob_base_free(xml.as_bytes(), &source)?;
        }
        assert!(pack_role_rights_blob_base_free(role(46).as_bytes(), &source).is_err());
        Ok(())
    }

    #[test]
    fn role_readback_refuses_foreign_markup_and_preserves_owned_object_boundaries() {
        let native = r#"<Rights xmlns="http://v8.1c.ru/8.2/roles"><object><name>Catalog.A</name><right><name>Read</name><value>true</value><restrictionByCondition><condition>x</condition></restrictionByCondition></right></object></Rights>"#;
        for source in [
            native.replace("http://v8.1c.ru/8.2/roles", "urn:foreign"),
            native.replace(
                "<condition>x</condition>",
                r#"<other:condition xmlns:other="urn:foreign">x</other:condition>"#,
            ),
            native.replace("<condition>", r#"<condition extension="unknown">"#),
            format!("<?unhandled data?>{native}"),
            format!("{native}unclaimed"),
            format!("{native}<![CDATA[unclaimed]]>"),
            format!("{native}&amp;"),
        ] {
            assert!(source_input_matches(source.as_bytes(), native.as_bytes(), &Fixed).is_err());
        }
        // A row cannot store an empty object. A nonempty owned entry whose
        // value diverges from `setForAttributesByDefault` (including an
        // explicit denial when the default is `true`, or an explicit grant
        // when the default is `false`) must survive the projection.
        let with_owned = |rights: &str| {
            native.replace(
                "</Rights>",
                &format!("<object><name>Catalog.A.Attribute.B</name>{rights}</object></Rights>"),
            )
        };
        assert!(
            source_input_matches(with_owned("").as_bytes(), native.as_bytes(), &Fixed).unwrap()
        );
        let owned_denial = with_owned("<right><name>View</name><value>false</value></right>");
        assert!(!source_input_matches(owned_denial.as_bytes(), native.as_bytes(), &Fixed).unwrap());
        let owned_default = with_owned("<right><name>View</name><value>true</value></right>");
        assert!(source_input_matches(owned_default.as_bytes(), native.as_bytes(), &Fixed).unwrap());
        let native_attr_false = native.replace(
            "<object>",
            "<setForAttributesByDefault>false</setForAttributesByDefault><object>",
        );
        let owned_grant = native_attr_false.replace(
            "</Rights>",
            "<object><name>Catalog.A.Attribute.B</name><right><name>View</name><value>true</value></right></object></Rights>",
        );
        assert!(
            !source_input_matches(owned_grant.as_bytes(), native_attr_false.as_bytes(), &Fixed)
                .unwrap()
        );
    }

    #[test]
    fn writes_termination_right_and_preserves_configuration_defaults() {
        use ibcmd_schema::configuration_rights::{
            EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START,
            EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START_UUID,
        };
        use std::io::Write;

        // The readback decodes with the process-wide extension-export state.
        let _export = crate::test_scratch::extension_export_lock();
        for flag in [false, true] {
            for explicit_modes in [false, true] {
                for termination_value in [false, true] {
                    let mut rights = vec![RightsRight {
                        name: "CollaborationSystemInfoBaseRegistration".into(),
                        value: !flag,
                        restrictions: vec![],
                    }];
                    if explicit_modes {
                        rights.extend(CONFIGURATION_MODE_RIGHT_NAMES.map(|name| RightsRight {
                            name: name.into(),
                            value: !flag,
                            restrictions: vec![],
                        }));
                    }
                    rights.extend([
                        RightsRight {
                            name: EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START.into(),
                            value: termination_value,
                            restrictions: vec![],
                        },
                        RightsRight {
                            name: "SaveUserData".into(),
                            value: !flag,
                            restrictions: vec![],
                        },
                    ]);
                    let mut expected = RightsDocument {
                        set_for_new_objects: flag,
                        set_for_attributes_by_default: true,
                        objects: vec![RightsObject {
                            name: "Configuration.C".into(),
                            rights,
                        }],
                        ..Default::default()
                    };
                    let written = write_role_rights_document(&expected, &Fixed).unwrap();
                    assert!(
                        String::from_utf8_lossy(&written.plain)
                            .contains(EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START_UUID)
                    );
                    let mut encoder = flate2::write::DeflateEncoder::new(
                        Vec::new(),
                        flate2::Compression::default(),
                    );
                    encoder.write_all(&written.plain).unwrap();
                    let blob = encoder.finish().unwrap();
                    let xml = crate::mssql_dump::role_rights_xml_from_blob(
                        &blob,
                        &written.object_refs,
                        &written.field_refs,
                    )
                    .unwrap();
                    // Explicit default rights are intentionally omitted by
                    // the native Configuration-root presentation convention.
                    expected.objects[0]
                        .rights
                        .retain(|right| right.value != flag);
                    assert_eq!(
                        parse_rights_xml(xml.as_bytes()).unwrap(),
                        expected,
                        "flag={flag}, modes={explicit_modes}, termination={termination_value}"
                    );
                }
            }
        }
    }
}
