use super::*;

#[test]
fn service_group_count_moves_suffix_only() {
    let mut fields = vec!["0"; 31];
    fields[0] = "22";
    fields[10] = "1";
    fields[14] = "2";
    fields[15] = "2";
    fields[21] = "1";
    fields[24] = "1";
    fields[28] = "3";
    fields[29] = "3";
    let refs = BTreeMap::new();
    let properties = measured_slots::read(
        "ContextMenu",
        &fields,
        &refs,
        false,
        &measured_slots::Options::new(),
    );
    assert!(properties.is_empty(), "{properties:?}");
    fields[12] = "42";
    fields[24] = "0";
    let properties = measured_slots::read(
        "ContextMenu",
        &fields,
        &refs,
        false,
        &measured_slots::Options::new(),
    );
    let mut xml = String::new();
    measured_slots::emit(&mut xml, &properties, 1);
    assert!(xml.contains("<Width>42</Width>"));
    assert!(xml.contains("<Visible>false</Visible>"));
    fields[21] = "2";
    assert!(
        measured_slots::read(
            "ContextMenu",
            &fields,
            &refs,
            false,
            &measured_slots::Options::new()
        )
        .is_empty()
    );
}

#[test]
fn button_order_uses_direct_siblings_and_retains_typed_values() {
    use measured_slots::Value;
    let mut xml = String::from(
        "<Button>\r\n\t<Type>UsualButton</Type>\r\n\t<CommandName>0</CommandName>\r\n\t<ExtendedTooltip><MinWidth>4</MinWidth></ExtendedTooltip>\r\n</Button>\r\n",
    );
    let properties = vec![
        ("MinWidth", Value::Scalar("2".into())),
        ("PlacementArea", Value::Scalar("autoCmds".into())),
    ];
    measured_slots::insert(&mut xml, "Button", &properties, 1).unwrap();
    measured_slots::insert(&mut xml, "Button", &properties, 1).unwrap();
    assert_eq!(
        xml,
        "<Button>\r\n\t<Type>UsualButton</Type>\r\n\t<MinWidth>2</MinWidth>\r\n\t<PlacementArea>autoCmds</PlacementArea>\r\n\t<CommandName>0</CommandName>\r\n\t<ExtendedTooltip><MinWidth>4</MinWidth></ExtendedTooltip>\r\n</Button>\r\n"
    );
    let mut invalid = String::from("<Button><CommandName>0</CommandName></Button>");
    assert_eq!(
        measured_slots::insert(&mut invalid, "Button", &properties, 1),
        Err(FormSchemaWriteError::InvalidControlXml)
    );
}

#[test]
fn column_zero_requires_a_value_list_owner() {
    let names = BTreeMap::from([("1".to_string(), "Choices".to_string())]);
    let mut bindings = FormOwnerScopedBindingIndexes::default();
    bindings.attribute_columns.insert(
        FormAttributeColumnKey {
            attribute_id: "1".into(),
            column_id: "0".into(),
        },
        Some("Value".into()),
    );
    let resolve = |index: &FormOwnerScopedBindingIndexes| {
        resolve_form_attribute_declared_column_path("{1,{0}}", "1", &names, index)
    };
    assert_eq!(resolve(&bindings), None);
    bindings.value_list_attribute_ids.insert("1".into());
    assert_eq!(resolve(&bindings).as_deref(), Some("Choices.Value"));
}

fn verify(
    xml: &str,
    tag: &'static str,
    properties: &measured_slots::Properties,
) -> Result<(), FormSchemaWriteError> {
    let mut checks = measurement_checks::Checks::default();
    checks.add("1", tag, properties)?;
    checks.verify(xml)
}

#[test]
fn a_stored_code_requires_its_own_element_or_attribute() {
    let mut fields = vec!["0"; 59];
    fields[0] = "37";
    fields[5] = "8";
    fields[55] = "99";
    let mut checks = Vec::new();
    measured_slots::require_stored(
        &mut checks,
        "CalendarField",
        &fields,
        0,
        &measured_slots::Options::new(),
    );
    let xml = "<CalendarField id=\"1\">\r\n\t<ContextMenu>\r\n\t\t<Enabled>false</Enabled>\r\n\t</ContextMenu>\r\n</CalendarField>\r\n";
    assert!(matches!(
        verify(xml, "CalendarField", &checks),
        Err(FormSchemaWriteError::UnwrittenControlProperty {
            property: "DisplayImportance",
            ..
        })
    ));
    let shortcut = vec![("Shortcut", measured_slots::Value::Required)];
    assert!(matches!(
        verify("<ContextMenu id=\"1\"/>", "ContextMenu", &shortcut),
        Err(FormSchemaWriteError::UnwrittenControlProperty {
            property: "Shortcut",
            ..
        })
    ));
    fields[55] = "0";
    fields[39] = "{6,16,9,1,1,99,1,1,0,0,0,0,0,0,0,0,1,1,0,1,0,0,1,0}";
    checks.clear();
    measured_slots::require_stored(
        &mut checks,
        "CalendarField",
        &fields,
        0,
        &measured_slots::Options::new(),
    );
    for name in ["Enabled", "SelectionMode"] {
        let entry = checks.iter().find(|(key, _)| *key == name).unwrap();
        let single = vec![entry.clone()];
        assert!(matches!(
            verify(xml, "CalendarField", &single),
            Err(FormSchemaWriteError::UnwrittenControlProperty { property, .. }) if property == name
        ));
    }
}

#[test]
fn scalar_guard_checks_both_sides_of_counted_children() {
    let mut fields = vec!["0"; 32];
    fields[0] = "22";
    fields[5] = "2";
    fields[20] = "{2,99,0,0,0,0,0,0,0,0,0,0}";
    fields[21] = "1";
    fields[29] = "99";
    let mut checks = Vec::new();
    measured_slots::require_stored(
        &mut checks,
        "ColumnGroup",
        &fields,
        0,
        &measured_slots::Options::new(),
    );
    for name in ["Group", "GroupHorizontalAlign"] {
        assert!(
            checks.contains(&(name, measured_slots::Value::Required)),
            "{checks:?}"
        );
    }
    fields[21] = "2";
    checks.clear();
    measured_slots::require_stored(
        &mut checks,
        "ColumnGroup",
        &fields,
        0,
        &measured_slots::Options::new(),
    );
    assert!(checks.is_empty());
}

#[test]
fn root_scalars_follow_counted_pairs_and_optional_blocks() {
    let raw = r#"{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,1,1,0,{0,1,0},{0},0,0,"","",1,{22,{0},0,0,0,},1,"",0,0,0,0,0,0,3,3,0,0,0,130,1,1,0,0,0,{50,0},1}"#;
    let fields = split_1c_braced_fields(raw, 0).unwrap();
    let properties = measured_slots::root(&fields);
    let check = |xml| {
        let mut checks = measurement_checks::Checks::default();
        checks.add("", "Form", &properties)?;
        checks.verify(xml)
    };
    check("<Form><ReadOnly>true</ReadOnly><Scale>130</Scale></Form>").unwrap();
    for (xml, name) in [
        (
            "<Form><ReadOnly>true</ReadOnly><BaseForm><Scale>130</Scale></BaseForm></Form>",
            "Scale",
        ),
        (
            "<Form><ChildItems><Table><ReadOnly>true</ReadOnly></Table></ChildItems><Scale>130</Scale></Form>",
            "ReadOnly",
        ),
    ] {
        assert!(
            matches!(check(xml), Err(FormSchemaWriteError::UnwrittenControlProperty { property, .. }) if property == name)
        );
    }
}

#[test]
fn an_unknown_bag_is_not_interpreted_as_an_option() {
    let mut fields = ["0"; 30];
    fields[0] = "22";
    fields[5] = "2";
    fields[20] = "{99,99,0,0,0,0,0,0,0,0,0,0}";
    let mut checks = Vec::new();
    measured_slots::require_stored(
        &mut checks,
        "ColumnGroup",
        &fields,
        0,
        &measured_slots::Options::new(),
    );
    assert!(checks.contains(&("PropertyBag.Revision", measured_slots::Value::Required)));
    assert!(!checks.iter().any(|(name, _)| *name == "Group"));
}

#[test]
fn a_tooltip_must_write_its_own_importance() {
    let item = FormChildItem {
        tag: "Button",
        id: "1".into(),
        extended_tooltip: Some(FormExtendedTooltip {
            stored_importance: true,
            ..FormExtendedTooltip::new("Tip".into(), "2".into())
        }),
        ..Default::default()
    };
    let mut checks = measurement_checks::Checks::default();
    checks.collect(None, &[item]).unwrap();
    let xml = r#"<Form><ChildItems><Button id="1" DisplayImportance="High"><ExtendedTooltip id="2"/></Button></ChildItems></Form>"#;
    assert!(
        matches!(checks.verify(xml), Err(FormSchemaWriteError::UnwrittenControlProperty { tag, property: "DisplayImportance" }) if tag == "ExtendedTooltip")
    );
}
