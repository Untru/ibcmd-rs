use super::*;

#[test]
fn configuration_rights_222_inherit_only_missing_pairs() {
    use ibcmd_schema::configuration_rights::CONFIGURATION_RIGHTS_222;
    for flag in [false, true] {
        let entry = |name: &str, value| RoleRight {
            name: name.into(),
            value,
            restrictions: Vec::new(),
        };
        let mut rights = RoleRights {
            set_for_new_objects: flag,
            set_for_attributes_by_default: true,
            independent_rights_of_child_objects: false,
            objects: vec![RoleObjectRights {
                name: "Configuration.C".into(),
                rights: vec![
                    entry("Administration", !flag),
                    entry("UsersRead", flag),
                    entry("Debug", !flag),
                    entry("SaveUserData", !flag),
                ],
                adopted: false,
                has_conditionless_restrictions: false,
            }],
            restriction_templates: Vec::new(),
        };
        for version in [
            InfobaseConfigSourceVersion::V2_20,
            InfobaseConfigSourceVersion::V2_21,
            InfobaseConfigSourceVersion::V2_22,
        ] {
            let xml = format_role_rights_xml_for_version(&rights, version).unwrap();
            let mut tail = xml.as_str();
            for name in CONFIGURATION_RIGHTS_222 {
                if version == InfobaseConfigSourceVersion::V2_22 && name != "UsersRead" {
                    let pair = format!("<name>{name}</name>\r\n\t\t\t<value>{}</value>", !flag);
                    tail = tail.split_once(pair.as_str()).unwrap().1;
                } else {
                    assert!(!xml.contains(name));
                }
            }
            assert!(tail.contains("SaveUserData"));
        }
        rights.objects[0]
            .rights
            .retain(|right| right.name != "Administration");
        let xml = format_role_rights_xml_for_version(&rights, InfobaseConfigSourceVersion::V2_22)
            .unwrap();
        assert!(!xml.contains("MainConfigurationChange"));
        assert!(xml.contains("Debug"));
    }
}

#[test]
fn role_rights_termination_follows_synthesized_or_scrambled_window_modes() {
    use ibcmd_schema::configuration_rights::{
        CONFIGURATION_MODE_RIGHT_NAMES, EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START,
    };
    for explicit_modes in [false, true] {
        let mut stored_names = vec![
            "CollaborationSystemInfoBaseRegistration",
            EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START,
        ];
        if explicit_modes {
            stored_names.extend(CONFIGURATION_MODE_RIGHT_NAMES.iter().rev().copied());
        }
        stored_names.push("SaveUserData");
        let pairs = stored_names
            .iter()
            .map(|name| format!(",{},1", role_right_uuid(name).unwrap()))
            .collect::<String>();
        let text = format!(
            "{{10,{{1,{{{{1,dddddddd-dddd-4ddd-dddd-dddddddddddd,0,0}},{{0{pairs}}}}}}},{{0}},0,1,0,4294967295}}"
        );
        let refs = BTreeMap::from([(
            "dddddddd-dddd-4ddd-dddd-dddddddddddd".into(),
            "Configuration.C".into(),
        )]);
        let rights =
            parse_role_rights_blob(&deflate_for_test(text.as_bytes()), &refs, &BTreeMap::new())
                .unwrap();
        let names = rights.objects[0]
            .rights
            .iter()
            .map(|right| right.name.as_str())
            .collect::<Vec<_>>();
        let mut expected = vec!["CollaborationSystemInfoBaseRegistration"];
        expected.extend(CONFIGURATION_MODE_RIGHT_NAMES);
        expected.extend([EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START, "SaveUserData"]);
        assert_eq!(names, expected, "explicit_modes={explicit_modes}");
    }
}
