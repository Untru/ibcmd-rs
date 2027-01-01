use super::*;

#[test]
fn marker_nine_needs_a_resolved_configuration_owner() {
    let owner = "dddddddd-dddd-4ddd-dddd-dddddddddddd";
    let save = ibcmd_1c_vocab::role_right_uuid(CONFIGURATION_MODE_GROUP_ANCHOR).unwrap();
    let text = format!(
        "{{9,{{1,{{{{1,{owner},0,0}},{{0,{save},0,{EXCLUSIVE_MODE_TERMINATION_AT_SESSION_START_UUID},1}}}}}},{{0}},4294967295,1,0,4294967295}}"
    );
    let stored = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
    let fields = BTreeMap::new();
    let parse = |refs: &BTreeMap<String, String>| parse_role_rights_blob(&stored, refs, &fields);
    assert!(parse(&BTreeMap::new()).is_none());
    assert!(parse(&BTreeMap::from([(owner.into(), "Catalog.C".into())])).is_none());
    assert!(parse(&BTreeMap::from([(owner.into(), "Configuration.C".into())])).is_some());
}

fn right(name: &str) -> RoleRight {
    RoleRight {
        name: name.to_owned(),
        value: true,
        restrictions: Vec::new(),
    }
}

fn object(name: &str, names: &[&str]) -> RoleObjectRights {
    RoleObjectRights {
        name: name.to_owned(),
        rights: names.iter().map(|name| right(name)).collect(),
        adopted: false,
        has_conditionless_restrictions: false,
    }
}

fn role(objects: Vec<RoleObjectRights>) -> RoleRights {
    RoleRights {
        set_for_new_objects: false,
        set_for_attributes_by_default: true,
        independent_rights_of_child_objects: false,
        objects,
        restriction_templates: Vec::new(),
    }
}

#[test]
fn extension_refuses_stored_configuration_rights_before_default_filtering() {
    for name in CONFIGURATION_RIGHTS_222 {
        for (adopted, conditionless, active) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            let mut root = object("Configuration.Sample", &[name]);
            root.adopted = adopted;
            root.has_conditionless_restrictions = conditionless;
            root.rights[0].value = false;
            let rights = role(vec![root]);
            for version in [
                InfobaseConfigSourceVersion::V2_20,
                InfobaseConfigSourceVersion::V2_21,
                InfobaseConfigSourceVersion::V2_22,
            ] {
                let error = format_role_rights_for_context(&rights, version, active).unwrap_err();
                assert!(error.to_string().contains(name));
            }
        }
    }
}

fn printed_rights(xml: &str) -> Vec<&str> {
    xml.split("\t\t<right>\r\n")
        .skip(1)
        .map(|tail| tail.split_once("</right>").unwrap().0)
        .collect()
}

fn printed_names(xml: &str) -> Vec<&str> {
    printed_rights(xml)
        .into_iter()
        .map(|block| {
            block
                .split_once("<name>")
                .unwrap()
                .1
                .split_once("</name>")
                .unwrap()
                .0
        })
        .collect()
}

#[test]
fn top_level_right_order_matches_the_complete_native_role() {
    let rights = role(vec![
        object(
            "Catalog.CovNativeRightsCatalog",
            &[
                "ViewDataHistory",
                "View",
                "ReadDataHistory",
                "Read",
                "UpdateDataHistoryVersionComment",
            ],
        ),
        object(
            "InformationRegister.CovNativeRightsRegister",
            &[
                "ViewDataHistory",
                "View",
                "TotalsControl",
                "ReadDataHistory",
                "Read",
            ],
        ),
    ]);
    let native = include_str!(
        "../../../../../tests/fixtures/1c-fixtures/coverage/8.3.27.2214/corpus-native-right-order/native/Roles/CovNativeRightsOrder/Ext/Rights.xml"
    );
    assert_eq!(format_role_rights_xml(&rights), native);
}

#[test]
fn top_level_right_order_covers_partial_lists_without_synthesizing_rights() {
    for (kind, native) in [
        (
            "Catalog",
            [
                "Read",
                "View",
                "ReadDataHistory",
                "UpdateDataHistoryVersionComment",
                "ViewDataHistory",
            ],
        ),
        (
            "InformationRegister",
            [
                "Read",
                "View",
                "TotalsControl",
                "ReadDataHistory",
                "ViewDataHistory",
            ],
        ),
    ] {
        for mask in 0u8..(1 << native.len()) {
            let expected = native
                .iter()
                .enumerate()
                .filter_map(|(index, name)| (mask & (1 << index) != 0).then_some(*name))
                .collect::<Vec<_>>();
            let reversed = expected.iter().rev().copied().collect::<Vec<_>>();
            let xml =
                format_role_rights_xml(&role(vec![object(&format!("{kind}.Sample"), &reversed)]));
            assert_eq!(printed_names(&xml), expected, "{kind}: mask {mask}");
        }
    }
}

#[test]
fn a_declared_field_uuid_keeps_its_position_even_with_a_standard_name() {
    let field = "bbbbbbbb-0000-4000-8000-000000000002";
    let names = BTreeMap::from([(field.to_string(), "Ref".to_string())]);
    let block = format!(r#"{{1,"WHERE FALSE",2,{{{{0}},{{0,{field}}}}},{{{{0}},{{-2}}}}}}"#);
    let parsed = parse_role_restriction_block(&block, &names, "Document.Test").unwrap();
    assert_eq!(parsed.fields, ["Ref", "Number"]);
}

#[test]
fn top_level_right_order_preserves_unknown_positions_duplicate_records_and_conditions() {
    let mut sample = object(
        "Catalog.Sample",
        &[
            "ViewDataHistory",
            "UnknownFirst",
            "Read",
            "Read",
            "UnknownLast",
            "UpdateDataHistoryVersionComment",
        ],
    );
    for (index, condition) in [
        (0, "WHERE HISTORY"),
        (2, "WHERE FIRST"),
        (3, "WHERE SECOND"),
    ] {
        sample.rights[index].value = false;
        sample.rights[index]
            .restrictions
            .push(RoleRightRestriction {
                fields: vec![format!("Field{index}")],
                condition: condition.to_owned(),
            });
    }
    sample.rights[5].value = false;
    let xml = format_role_rights_xml(&role(vec![sample]));
    assert_eq!(
        printed_names(&xml),
        [
            "Read",
            "UnknownFirst",
            "Read",
            "ViewDataHistory",
            "UnknownLast"
        ]
    );
    let blocks = printed_rights(&xml);
    for (position, field, condition) in [
        (0, "Field2", "WHERE FIRST"),
        (2, "Field3", "WHERE SECOND"),
        (3, "Field0", "WHERE HISTORY"),
    ] {
        assert!(blocks[position].contains("<value>false</value>"));
        assert!(blocks[position].contains(&format!("<field>{field}</field>")));
        assert!(blocks[position].contains(&format!("<condition>{condition}</condition>")));
    }
}

#[test]
fn top_level_right_order_keeps_false_grants_after_default_filtering() {
    let mut sample = object(
        "Catalog.Sample",
        &[
            "ViewDataHistory",
            "Read",
            "UpdateDataHistoryVersionComment",
            "Unknown",
        ],
    );
    for index in [0, 2, 3] {
        sample.rights[index].value = false;
    }
    let mut rights = role(vec![sample]);
    rights.set_for_new_objects = true;
    let xml = format_role_rights_xml(&rights);
    assert_eq!(
        printed_names(&xml),
        [
            "UpdateDataHistoryVersionComment",
            "ViewDataHistory",
            "Unknown"
        ]
    );
    assert_eq!(xml.matches("<value>false</value>").count(), 3);
}

#[test]
fn top_level_right_order_leaves_other_families_nested_objects_and_object_order_unchanged() {
    let names = ["ViewDataHistory", "Read", "UpdateDataHistoryVersionComment"];
    for name in [
        "Document.Sample",
        "AccumulationRegister.Sample",
        "Catalog.Sample.Attribute.Value",
        "InformationRegister.Sample.Dimension.Value",
    ] {
        let xml = format_role_rights_xml(&role(vec![object(name, &names)]));
        assert_eq!(printed_names(&xml), names, "{name}");
    }
    let xml = format_role_rights_xml(&role(vec![
        object("InformationRegister.First", &["ViewDataHistory", "Read"]),
        object("Catalog.Second", &["ViewDataHistory", "Read"]),
    ]));
    assert!(
        xml.find("<name>InformationRegister.First</name>").unwrap()
            < xml.find("<name>Catalog.Second</name>").unwrap()
    );
}
