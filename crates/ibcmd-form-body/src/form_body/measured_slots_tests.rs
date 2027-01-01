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
    checks.add("1", "Probe", tag, properties)?;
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
        checks.add("", "", "Form", &properties)?;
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
    assert_eq!(
        verify("<ColumnGroup id=\"1\"/>", "ColumnGroup", &checks),
        Err(FormSchemaWriteError::UnknownControlBag {
            tag: "ColumnGroup",
            id: "1".into(),
            name: "Probe".into(),
            property: "PropertyBag.Revision",
            revision: "99".into(),
            members: 12,
        })
    );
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
    assert_eq!(
        checks.verify(xml),
        Err(FormSchemaWriteError::UnwrittenControlProperty {
            tag: "ExtendedTooltip".into(),
            name: "Tip".into(),
            id: "2".into(),
            property: "DisplayImportance",
        })
    );
}

#[test]
fn measured_options_cover_the_reader_tables_and_short_bags() {
    use ibcmd_format_schema::form::{self, FORM_BAG_REVISIONS};

    fn check(wrapper: &str, kind: &str, tag: &str, rev: &str, len: usize) {
        let fields = [wrapper, "", "", "", "", kind];
        let mut options = vec!["0"; len];
        options[0] = rev;
        assert!(
            FormFieldSchema::measured_options(wrapper, tag, &fields, 0, &options),
            "{wrapper} {tag} {rev}/{len}"
        );
    }

    for spec in FORM_BAG_REVISIONS {
        let wrapper = spec.owner_v8_3_rev;
        let kind = spec.kind_code;
        let tag = match (wrapper, kind) {
            ("22", _) => form::form_group_tag_from_code(kind).unwrap(),
            ("12", "0") => "LabelDecoration",
            ("12", "1") => "PictureDecoration",
            ("37", "9") => "ProgressBarField",
            ("37", "10") => "TrackBarField",
            ("37", "11") => "ChartField",
            ("37", "12") => "GanttChartField",
            ("37", "13") => "DendrogramField",
            ("37", "18") => "PeriodField",
            ("37", _) => form::form_field_tag_from_discriminator(wrapper, kind).unwrap(),
            _ => panic!("unknown bag owner {wrapper} kind {kind}"),
        };
        check(wrapper, kind, tag, spec.bag_v8_3_rev, spec.bag_v8_3_len);
    }
    for (tag, layout) in FORM_DOCUMENT_FIELD_GEOMETRY {
        let kind = FORM_BAG_REVISIONS
            .iter()
            .find(|spec| {
                FormFieldTitleLocationSchema::from_raw_layout(
                    spec.owner_v8_3_rev,
                    59,
                    tag,
                    0,
                    Some(spec.kind_code),
                )
                .is_some()
            })
            .unwrap()
            .kind_code;
        check("37", kind, tag, layout.discriminator, layout.len);
    }
    // These reader layouts have no bidirectional 8.5 conversion entry.
    for (wrapper, kind, tag, rev, len) in [
        ("37", "2", "InputField", "32", 62),
        ("37", "3", "CheckBoxField", "10", 12),
        ("37", "6", "SpreadSheetDocumentField", "12", 31),
        ("37", "12", "GanttChartField", "1", 11),
        ("37", "12", "GanttChartField", "2", 12),
        ("22", "3", "Pages", "3", 5),
        ("22", "4", "Page", "17", 18),
        ("22", "5", "UsualGroup", "28", 28),
        ("22", "9", "AutoCommandBar", "1", 4),
        ("12", "1", "PictureDecoration", "2", 11),
        ("12", "1", "PictureDecoration", "3", 12),
        ("5", "0", "SearchStringAddition", "1", 11),
        ("5", "1", "ViewStatusAddition", "1", 16),
        ("5", "2", "SearchControlAddition", "1", 11),
    ] {
        check(wrapper, kind, tag, rev, len);
    }
}

#[test]
fn picture_decoration_v2_exports_the_complete_form() {
    let layout = concat!(
        r#"{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},0,1,"#,
        "11111111-1111-4111-8111-111111111111,",
        r#"{12,{31,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,1,"Symbol",{1,0},{1,0},1,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,"#,
        r#"{2,{4,3,{0},"",-1,-1,0,{{#base64:iVBORw0KGgo=}},0,""},0,0,0,{1,0},{3,4,{0}},{3,0,{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e},0,0,{0,1,0}},"#,
        "1,{0},1,2,{1,{1,0},0},0,1,{0},1,0,0,1,0,3,3,0,0},",
        r#""","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1}"#,
    );
    let body = ParsedFormBodyBlob {
        revision: crate::FormBodyRevision::V4,
        layout: layout.into(),
        module_text: String::new(),
        trailing: Vec::new(),
        trailing_fields: 7,
    };
    let xml = extract_form_body_xml_from_body_timed(
        &body,
        &FormParseContext::new(
            &BTreeMap::new(),
            &BTreeSet::new(),
            &DcsTypeIndex::new(),
            &BTreeMap::new(),
            &Arc::new(BTreeMap::new()),
            &InformationRegisterFieldReferenceIndex::default(),
            &Arc::new(InformationRegisterMasterDimensionIndex::new()),
            None,
            None,
        ),
        None,
    )
    .expect("revision 2 has no FileDragMode or ImageScale");
    assert!(xml.contains(r#"<PictureDecoration name="Symbol" id="31">"#));
    assert!(xml.contains("<xr:Abs>Picture.png</xr:Abs>"));
    assert!(xml.contains("</Form>"));
}

fn gantt(id: &str) -> FormChildItem {
    use measured_slots::Value::Required;
    let bar = FormChildItem {
        tag: "AutoCommandBar",
        name: "Bar".into(),
        id: "0".into(),
        autofill: Some(false),
        measured: vec![("Autofill", Required)],
        ..Default::default()
    };
    let table = FormChildItem {
        tag: "Table",
        name: "Rows".into(),
        id: "0".into(),
        width: Some("42".into()),
        measured: vec![("Width", Required)],
        child_items: vec![bar],
        ..Default::default()
    };
    FormChildItem {
        tag: "GanttChartField",
        name: format!("Chart{id}"),
        id: id.into(),
        child_items: vec![table],
        ..Default::default()
    }
}

fn gantt_xml(items: &mut [FormChildItem]) -> (String, measurement_checks::Checks) {
    let mut checks = measurement_checks::Checks::default();
    renumber_form_zero_item_ids(None, items).unwrap();
    checks.collect(None, items).unwrap();
    let children = format_form_child_items_xml(items, 1).unwrap();
    (format!("<Form>{children}</Form>"), checks)
}

#[test]
fn gantt_table_and_its_bar_check_their_published_ids() {
    let mut chart = gantt("41");
    let table = &mut chart.child_items[0];
    table.extended_tooltip = Some(FormExtendedTooltip::new("Tip".into(), "0".into()));
    table.child_items.push(FormChildItem {
        tag: "ContextMenu",
        name: "Menu".into(),
        id: "0".into(),
        ..Default::default()
    });
    let (xml, checks) = gantt_xml(&mut [chart]);
    assert!(xml.contains(r#"<Table name="Rows" id="0">"#));
    assert!(xml.contains("<Width>42</Width>"));
    assert!(xml.contains(r#"<ContextMenu name="Menu" id="42""#));
    assert!(xml.contains(r#"<AutoCommandBar name="Bar" id="43">"#));
    assert!(xml.contains(r#"<ExtendedTooltip name="Tip" id="44""#));
    assert!(xml.contains("<Autofill>false</Autofill>"));
    checks.verify(&xml).unwrap();
}

#[test]
fn two_gantt_tables_keep_separate_requirements_in_document_order() {
    let (xml, checks) = gantt_xml(&mut [gantt("7"), gantt("2")]);
    assert_eq!(xml.matches(r#"<Table name="Rows" id="0">"#).count(), 2);
    assert!(xml.contains(r#"<AutoCommandBar name="Bar" id="8">"#));
    assert!(xml.contains(r#"<AutoCommandBar name="Bar" id="9">"#));
    checks.verify(&xml).unwrap();

    // The first table still occupies its position when it has no requirements.
    let mut first = gantt("7");
    first.child_items[0].measured.clear();
    let mut second = gantt("2");
    second.child_items[0].width = None;
    let (xml, checks) = gantt_xml(&mut [first, second]);
    assert!(matches!(
        checks.verify(&xml),
        Err(FormSchemaWriteError::UnwrittenControlProperty {
            property: "Width",
            ..
        })
    ));
}

#[test]
fn duplicate_nonzero_control_id_names_both_items_and_the_property() {
    let mut checks = measurement_checks::Checks::default();
    let properties = [("Width", measured_slots::Value::Required)];
    checks.add("7", "First", "Table", &properties).unwrap();
    assert_eq!(
        checks.add("7", "Second", "LabelField", &properties),
        Err(FormSchemaWriteError::DuplicateControlId {
            tag: "LabelField",
            id: "7".into(),
            name: "Second".into(),
            previous_name: "First".into(),
            property: "Width",
        })
    );
}

#[test]
fn measured_options_cover_the_reader_tables_and_short_bags() {
    use ibcmd_format_schema::form::{self, FORM_BAG_REVISIONS};

    fn check(wrapper: &str, kind: &str, tag: &str, rev: &str, len: usize) {
        let fields = [wrapper, "", "", "", "", kind];
        let mut options = vec!["0"; len];
        options[0] = rev;
        assert!(
            FormFieldSchema::measured_options(wrapper, tag, &fields, 0, &options),
            "{wrapper} {tag} {rev}/{len}"
        );
    }

    for spec in FORM_BAG_REVISIONS {
        let wrapper = spec.owner_v8_3_rev;
        let kind = spec.kind_code;
        let tag = match (wrapper, kind) {
            ("22", _) => form::form_group_tag_from_code(kind).unwrap(),
            ("12", "0") => "LabelDecoration",
            ("12", "1") => "PictureDecoration",
            ("37", "9") => "ProgressBarField",
            ("37", "10") => "TrackBarField",
            ("37", "11") => "ChartField",
            ("37", "12") => "GanttChartField",
            ("37", "13") => "DendrogramField",
            ("37", "18") => "PeriodField",
            ("37", _) => form::form_field_tag_from_discriminator(wrapper, kind).unwrap(),
            _ => panic!("unknown bag owner {wrapper} kind {kind}"),
        };
        check(wrapper, kind, tag, spec.bag_v8_3_rev, spec.bag_v8_3_len);
    }
    for (tag, layout) in FORM_DOCUMENT_FIELD_GEOMETRY {
        let kind = FORM_BAG_REVISIONS
            .iter()
            .find(|spec| {
                FormFieldTitleLocationSchema::from_raw_layout(
                    spec.owner_v8_3_rev,
                    59,
                    tag,
                    0,
                    Some(spec.kind_code),
                )
                .is_some()
            })
            .unwrap()
            .kind_code;
        check("37", kind, tag, layout.discriminator, layout.len);
    }
    // These reader layouts have no bidirectional 8.5 conversion entry.
    for (wrapper, kind, tag, rev, len) in [
        ("37", "2", "InputField", "32", 62),
        ("37", "3", "CheckBoxField", "10", 12),
        ("37", "6", "SpreadSheetDocumentField", "12", 31),
        ("37", "12", "GanttChartField", "1", 11),
        ("37", "12", "GanttChartField", "2", 12),
        ("22", "3", "Pages", "3", 5),
        ("22", "4", "Page", "17", 18),
        ("22", "5", "UsualGroup", "28", 28),
        ("22", "9", "AutoCommandBar", "1", 4),
        ("12", "1", "PictureDecoration", "2", 11),
        ("12", "1", "PictureDecoration", "3", 12),
        ("5", "0", "SearchStringAddition", "1", 11),
        ("5", "1", "ViewStatusAddition", "1", 16),
        ("5", "2", "SearchControlAddition", "1", 11),
    ] {
        check(wrapper, kind, tag, rev, len);
    }
}

#[test]
fn picture_decoration_v2_exports_the_complete_form() {
    let layout = concat!(
        r#"{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,0,{0,1,0},{0},0,1,"#,
        "11111111-1111-4111-8111-111111111111,",
        r#"{12,{31,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,1,"Symbol",{1,0},{1,0},1,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,"#,
        r#"{2,{4,3,{0},"",-1,-1,0,{{#base64:iVBORw0KGgo=}},0,""},0,0,0,{1,0},{3,4,{0}},{3,0,{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e},0,0,{0,1,0}},"#,
        "1,{0},1,2,{1,{1,0},0},0,1,{0},1,0,0,1,0,3,3,0,0},",
        r#""","",0,1,"",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1}"#,
    );
    let body = ParsedFormBodyBlob {
        revision: crate::FormBodyRevision::V4,
        layout: layout.into(),
        module_text: String::new(),
        trailing: Vec::new(),
        trailing_fields: 7,
    };
    let xml = extract_form_body_xml_from_body_timed(
        &body,
        &FormParseContext::new(
            &BTreeMap::new(),
            &BTreeSet::new(),
            &DcsTypeIndex::new(),
            &BTreeMap::new(),
            &Arc::new(BTreeMap::new()),
            &InformationRegisterFieldReferenceIndex::default(),
            &Arc::new(InformationRegisterMasterDimensionIndex::new()),
            None,
            None,
        ),
        None,
    )
    .expect("revision 2 has no FileDragMode or ImageScale");
    assert!(xml.contains(r#"<PictureDecoration name="Symbol" id="31">"#));
    assert!(xml.contains("<xr:Abs>Picture.png</xr:Abs>"));
    assert!(xml.contains("</Form>"));
}
