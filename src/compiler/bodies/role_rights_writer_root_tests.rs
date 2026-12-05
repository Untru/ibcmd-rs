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
    fn adopted_standard_attribute_rights_keep_grants_against_attribute_default() {
        use crate::module_blob::{
            MetadataSourceContext, inflate_raw, pack_role_rights_blob_base_free,
        };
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
            <right><name>View</name><value>false</value></right></object></Rights>"#;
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
        let out = crate::mssql_dump::role_rights_xml_from_blob(
            &packed.blob,
            &written.object_refs,
            &written.field_refs,
        )
        .unwrap();
        assert!(!out.contains("Catalog.A.StandardAttribute.Description"));
        assert!(out.contains("Catalog.A.Attribute.B"));
        let edited = String::from_utf8_lossy(xml).replace(
            "<name>Edit</name><value>false</value>",
            "<name>Edit</name><value>true</value>",
        );
        assert!(!source_input_matches(edited.as_bytes(), out.as_bytes(), &source).unwrap());
        assert!(temp.starts_with(std::env::temp_dir()));
    }

    #[test]
    fn base_free_role_readback_accepts_only_measured_equal_default_projection() {
        use crate::module_blob::{
            MetadataSourceContext, inflate_raw, pack_role_rights_blob_base_free,
        };
        let temp = std::env::temp_dir().join(format!(
            "ibcmd-role-default-readback-{}",
            uuid::Uuid::new_v4()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&temp);
        std::fs::create_dir_all(temp.join("Catalogs")).unwrap();
        std::fs::write(temp.join("Configuration.xml"), br#"<MetaDataObject><Configuration uuid="cccccccc-0000-4000-8000-000000000003"><Properties><Name>C</Name></Properties></Configuration></MetaDataObject>"#).unwrap();
        std::fs::write(temp.join("Catalogs/A.xml"), br#"<MetaDataObject><Catalog uuid="aaaaaaaa-0000-4000-8000-000000000001"><Properties><Name>A</Name></Properties></Catalog></MetaDataObject>"#).unwrap();
        let context = MetadataSourceContext::new(temp);
        for version in ["2.20", "2.21"] {
            for default in [false, true] {
                let document = |right: bool| {
                    format!(
                        r#"<?xml version="1.0" encoding="UTF-8"?><Rights xmlns="http://v8.1c.ru/8.2/roles" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="Rights" version="{version}"><setForNewObjects>{default}</setForNewObjects><setForAttributesByDefault>true</setForAttributesByDefault><independentRightsOfChildObjects>false</independentRightsOfChildObjects><object><name>Catalog.A</name><right><name>Read</name><value>{right}</value></right><right><name>View</name><value>{right}</value></right></object></Rights>"#
                    )
                };
                for value in [default, !default] {
                    let xml = document(value);
                    let written =
                        write_role_rights(xml.as_bytes(), context.role_rights_source()).unwrap();
                    let packed = pack_role_rights_blob_base_free(xml.as_bytes(), &context).unwrap();
                    assert_eq!(
                        inflate_raw(&packed.blob).unwrap(),
                        written.plain,
                        "the authored explicit rights must remain stored"
                    );
                    let exported = crate::mssql_dump::role_rights_xml_from_blob(
                        &packed.blob,
                        &written.object_refs,
                        &written.field_refs,
                    )
                    .unwrap();
                    let parsed = parse_rights_xml(exported.as_bytes()).unwrap();
                    let authored = parse_rights_xml(xml.as_bytes()).unwrap();
                    if value == default {
                        assert!(
                            parsed.objects.is_empty(),
                            "the measured exporter hides equal-default top-level rights"
                        );
                    } else {
                        assert_eq!(
                            parsed, authored,
                            "non-default grants and denials must remain explicit"
                        );
                    }
                }
                let invalid = document(default).replace("Catalog.A", "Catalog.Unknown");
                assert!(pack_role_rights_blob_base_free(invalid.as_bytes(), &context).is_err());
                let invalid =
                    document(default).replace("<name>Read</name>", "<name>Unknown</name>");
                assert!(pack_role_rights_blob_base_free(invalid.as_bytes(), &context).is_err());
                let invalid =
                    document(default).replace("<Rights xmlns=", "<Rights unknown=\"1\" xmlns=");
                assert!(pack_role_rights_blob_base_free(invalid.as_bytes(), &context).is_err());
            }
        }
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
        let empty_owned = native.replace(
            "</Rights>",
            "<object><name>Catalog.B</name></object></Rights>",
        );
        assert!(
            !source_input_matches(empty_owned.as_bytes(), native.as_bytes(), &Fixed)
                .unwrap_or(false)
        );
    }

    #[test]
    fn writes_termination_right_and_preserves_configuration_defaults() {
        use ibcmd_schema::configuration_rights::{
            EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START,
            EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START_UUID,
        };
        use std::io::Write;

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
