use ibcmd_metadata_blob::role_rights_writer::{
    RoleRightsSource, source_input_matches, write_role_rights,
};

struct SyntheticSource {
    adopted_config: bool,
    adopted_catalog: bool,
}

impl RoleRightsSource for SyntheticSource {
    fn metadata_object_uuid(&self, reference: &str) -> Result<String, String> {
        match reference {
            "Configuration.Test" => Ok("11111111-0000-4000-8000-000000000001".to_string()),
            "Catalog.Test" => Ok("22222222-0000-4000-8000-000000000002".to_string()),
            "Catalog.Test.Attribute.Title" => {
                Ok("22222222-0000-4000-8000-000000000003".to_string())
            }
            "Catalog.Test.Command.Open" => Ok("22222222-0000-4000-8000-000000000004".to_string()),
            _ => Err(reference.to_string()),
        }
    }

    fn declared_field_uuid(&self, _object: &str, _field: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn is_adopted_object(&self, reference: &str) -> Result<bool, String> {
        if reference == "Configuration.Test" {
            return Ok(self.adopted_config);
        }
        if reference == "Catalog.Test" {
            return Ok(self.adopted_catalog);
        }
        Ok(false)
    }
}

fn rights_xml(set_for_new: bool, set_for_attrs: bool, objects: &str) -> String {
    format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<Rights xmlns=\"http://v8.1c.ru/8.2/roles\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"Rights\" version=\"2.20\">\r\n\
\t<setForNewObjects>{set_for_new}</setForNewObjects>\r\n\
\t<setForAttributesByDefault>{set_for_attrs}</setForAttributesByDefault>\r\n\
\t<independentRightsOfChildObjects>false</independentRightsOfChildObjects>\r\n\
{objects}</Rights>"
    )
}

#[test]
fn case_a_top_level_default_false_right_matches_readback_without_it() {
    let source = SyntheticSource {
        adopted_config: false,
        adopted_catalog: false,
    };
    let expected = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test</name>\r\n\
\t\t<right><name>Read</name><value>true</value></right>\r\n\
\t\t<right><name>Edit</name><value>false</value></right>\r\n\
\t</object>\r\n",
    );
    let actual = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test</name>\r\n\
\t\t<right><name>Read</name><value>true</value></right>\r\n\
\t</object>\r\n",
    );
    assert!(write_role_rights(expected.as_bytes(), &source).is_ok());
    assert!(source_input_matches(expected.as_bytes(), actual.as_bytes(), &source).unwrap());

    // When an object's only explicit right equals setForNewObjects, native readback omits the whole object.
    let only_default = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test</name>\r\n\
\t\t<right><name>Edit</name><value>false</value></right>\r\n\
\t</object>\r\n",
    );
    let empty_readback = rights_xml(false, true, "");
    assert!(
        source_input_matches(only_default.as_bytes(), empty_readback.as_bytes(), &source).unwrap()
    );
}

#[test]
fn case_b_configuration_termination_right_equal_to_set_for_new_objects_matches() {
    // Both adopted (extension root, value-only mode) and own (main configuration root).
    for adopted_config in [true, false] {
        let source = SyntheticSource {
            adopted_config,
            adopted_catalog: false,
        };
        let (expected, actual) = if adopted_config {
            let expected = rights_xml(
                true,
                true,
                "\t<object>\r\n\
\t\t<name>Configuration.Test</name>\r\n\
\t\t<right><name>Administration</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeNormal</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeWorkplace</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeEmbeddedWorkplace</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeFullscreenWorkplace</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeKiosk</name><value>true</value></right>\r\n\
\t\t<right><name>AnalyticsSystemClient</name><value>true</value></right>\r\n\
\t\t<right><name>ExclusiveModeTerminationAtSessionStart</name><value>true</value></right>\r\n\
\t\t<right><name>SaveUserData</name><value>true</value></right>\r\n\
\t</object>\r\n",
            );
            let actual = rights_xml(
                true,
                true,
                "\t<object>\r\n\
\t\t<name>Configuration.Test</name>\r\n\
\t\t<right><name>Administration</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeNormal</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeWorkplace</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeEmbeddedWorkplace</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeFullscreenWorkplace</name><value>true</value></right>\r\n\
\t\t<right><name>MainWindowModeKiosk</name><value>true</value></right>\r\n\
\t\t<right><name>AnalyticsSystemClient</name><value>true</value></right>\r\n\
\t\t<right><name>SaveUserData</name><value>true</value></right>\r\n\
\t</object>\r\n",
            );
            (expected, actual)
        } else {
            let expected = rights_xml(
                true,
                true,
                "\t<object>\r\n\
\t\t<name>Configuration.Test</name>\r\n\
\t\t<right><name>Administration</name><value>false</value></right>\r\n\
\t\t<right><name>ExclusiveModeTerminationAtSessionStart</name><value>true</value></right>\r\n\
\t</object>\r\n",
            );
            let actual = rights_xml(
                true,
                true,
                "\t<object>\r\n\
\t\t<name>Configuration.Test</name>\r\n\
\t\t<right><name>Administration</name><value>false</value></right>\r\n\
\t</object>\r\n",
            );
            (expected, actual)
        };
        assert!(write_role_rights(expected.as_bytes(), &source).is_ok());
        assert!(
            source_input_matches(expected.as_bytes(), actual.as_bytes(), &source).unwrap(),
            "adopted_config={adopted_config}"
        );
    }
}

#[test]
fn nested_attribute_defaults_and_action_categories_follow_renderer_rules() {
    let source = SyntheticSource {
        adopted_config: false,
        adopted_catalog: false,
    };
    let expected = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test.Attribute.Title</name>\r\n\
\t\t<right><name>View</name><value>true</value></right>\r\n\
\t\t<right><name>Edit</name><value>false</value></right>\r\n\
\t</object>\r\n\
\t<object>\r\n\
\t\t<name>Catalog.Test.Command.Open</name>\r\n\
\t\t<right><name>View</name><value>true</value></right>\r\n\
\t</object>\r\n",
    );
    let actual = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test.Attribute.Title</name>\r\n\
\t\t<right><name>Edit</name><value>false</value></right>\r\n\
\t</object>\r\n\
\t<object>\r\n\
\t\t<name>Catalog.Test.Command.Open</name>\r\n\
\t\t<right><name>View</name><value>true</value></right>\r\n\
\t</object>\r\n",
    );
    assert!(source_input_matches(expected.as_bytes(), actual.as_bytes(), &source).unwrap());

    // Action-like Command.Open View=true must NOT be dropped even though setForAttributesByDefault=true.
    let missing_command = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test.Attribute.Title</name>\r\n\
\t\t<right><name>Edit</name><value>false</value></right>\r\n\
\t</object>\r\n",
    );
    assert!(
        !source_input_matches(expected.as_bytes(), missing_command.as_bytes(), &source).unwrap()
    );
}

#[test]
fn genuine_right_or_restriction_mismatch_still_fails_closed() {
    let source = SyntheticSource {
        adopted_config: false,
        adopted_catalog: false,
    };

    // Missing non-default grant must fail.
    let expected_grant = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test</name>\r\n\
\t\t<right><name>Read</name><value>true</value></right>\r\n\
\t\t<right><name>Update</name><value>true</value></right>\r\n\
\t</object>\r\n",
    );
    let actual_missing = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test</name>\r\n\
\t\t<right><name>Read</name><value>true</value></right>\r\n\
\t</object>\r\n",
    );
    assert!(
        !source_input_matches(
            expected_grant.as_bytes(),
            actual_missing.as_bytes(),
            &source
        )
        .unwrap()
    );

    // Opposite right value must fail.
    let actual_flipped = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test</name>\r\n\
\t\t<right><name>Read</name><value>true</value></right>\r\n\
\t\t<right><name>Update</name><value>false</value></right>\r\n\
\t</object>\r\n",
    );
    assert!(
        !source_input_matches(
            expected_grant.as_bytes(),
            actual_flipped.as_bytes(),
            &source
        )
        .unwrap()
    );

    // A default-valued right carrying an RLS restriction must NOT be omitted.
    let expected_restricted = rights_xml(
        false,
        true,
        "\t<object>\r\n\
\t\t<name>Catalog.Test</name>\r\n\
\t\t<right><name>Read</name><value>false</value>\
<restrictionByCondition><condition>TRUE</condition></restrictionByCondition></right>\r\n\
\t</object>\r\n",
    );
    let empty_actual = rights_xml(false, true, "");
    assert!(
        !source_input_matches(
            expected_restricted.as_bytes(),
            empty_actual.as_bytes(),
            &source
        )
        .unwrap()
    );
}
