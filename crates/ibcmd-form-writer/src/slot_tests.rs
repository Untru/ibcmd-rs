//! Managed-form writer, storage and XML reader regressions.
use super::*;
use ibcmd_schema::form_slots;

fn xml_item(tag: &str, property: &str, value: &str) -> Result<FormXmlChildItem> {
    let xml = format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><{tag} name="Control" id="1"><{property}>{value}</{property}><ContextMenu name="Menu" id="2"/><ExtendedTooltip name="Tip" id="3"/></{tag}></ChildItems></Form>"#
    );
    validate_form_xml_document(xml.as_bytes())?;
    let properties = parse_writable_form(xml.as_bytes())?;
    properties
        .child_items
        .into_iter()
        .find(|item| item.tag == tag)
        .ok_or_else(|| anyhow!("missing {tag}"))
}

#[test]
fn measured_root_codes_are_accepted_by_the_native_writer() -> Result<()> {
    for property in [
        "AutoTime",
        "UsePostingMode",
        "AutoShowState",
        "ViewModeApplicationOnSetReportResult",
    ] {
        let rule = form_slots::property("Form", property).unwrap();
        for (xml, wire) in &rule.wire_mappings {
            let code = match property {
                "AutoTime" => form_auto_time_code(parse_form_auto_time_xml(
                    FormReadMode::PreserveExplicit,
                    xml,
                )?),
                "UsePostingMode" => form_use_posting_mode_code(parse_form_use_posting_mode_xml(
                    FormReadMode::PreserveExplicit,
                    xml,
                )?),
                "AutoShowState" => form_auto_show_state_code(parse_form_auto_show_state_xml(
                    FormReadMode::PreserveExplicit,
                    xml,
                )?),
                _ => form_view_mode_application_on_set_report_result_code(
                    parse_form_view_mode_application_on_set_report_result_xml(
                        FormReadMode::PreserveExplicit,
                        xml,
                    )?,
                ),
            };
            assert_eq!(code, wire[0], "Form.{property}={xml}");
            let class = match property {
                "AutoTime" => FORM_AUTO_TIME_UUID,
                "UsePostingMode" => FORM_USE_POSTING_MODE_UUID,
                "AutoShowState" => FORM_CONVERSATIONS_REPRESENTATION_UUID,
                _ => FORM_VIEW_MODE_APPLICATION_ON_SET_REPORT_RESULT_UUID,
            };
            let key = rule.bag_key.unwrap().to_string();
            let entry = format!(r##"{{"#",{class},{code}}}"##);
            assert!(
                is_measured_stored_root_value(&key, &entry),
                "{property}={xml}"
            );
        }
    }
    Ok(())
}

#[test]
fn input_assist_codes_follow_the_oracle_including_explicit_defaults() -> Result<()> {
    for (index, property) in [
        "AutoShowClearButtonMode",
        "AutoShowOpenButtonMode",
        "AutoCorrectionOnTextInput",
        "SpellCheckingOnTextInput",
        "AutoCapitalizationOnTextInput",
        "SpecialTextInputMode",
        "OnScreenKeyboardReturnKeyText",
        "AutofillHint",
    ]
    .into_iter()
    .enumerate()
    {
        let rule = form_slots::property("InputField", property).unwrap();
        for (xml, wire) in &rule.wire_mappings {
            let item = xml_item("InputField", property, xml)?;
            assert_eq!(
                native_text_input_tail(&item)?[index],
                wire[0],
                "{property}={xml}"
            );
        }
    }
    Ok(())
}

fn write_record(item: &FormXmlChildItem) -> Result<String> {
    let paths = NativeDataPaths {
        attributes: &[],
        items: &[],
        form: DataPathForm::default(),
        source: None,
        implicit_label_columns: BTreeSet::new(),
        anonymous_skeleton_services: false,
        fresh_modern: false,
    };
    let (_, record) = format_native_child_item(
        item,
        false,
        &paths,
        &BTreeMap::new(),
        &BTreeMap::new(),
        "",
        None,
        None,
    )?;
    Ok(record)
}

fn export_record(record: &str) -> Result<String> {
    use ibcmd_form_body::form_body::{format_form_child_items_xml, parse_form_child_item};
    let decoded = parse_form_child_item(
        record,
        None,
        None,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &[],
        &BTreeMap::new(),
    )
    .ok_or_else(|| anyhow!("field record was not recognized"))?;
    format_form_child_items_xml(&[decoded], 0).map_err(|error| anyhow!("{error:?}"))
}

pub(super) fn at<'a>(mut record: &'a str, path: &[usize]) -> Result<&'a str> {
    for &slot in path {
        let fields = scan_braced_fields(record, 0)?;
        let range = fields
            .get(slot)
            .ok_or_else(|| anyhow!("missing slot {slot} in {path:?}"))?;
        record = &record[range.clone()];
    }
    Ok(record)
}

#[test]
fn independent_colour_slots_preserve_the_xml_tag() -> Result<()> {
    for (tag, property) in [
        ("CheckBoxField", "TextColor"),
        ("CheckBoxField", "BorderColor"),
        ("CheckBoxField", "BackColor"),
        ("RadioButtonField", "BackColor"),
        ("RadioButtonField", "BorderColor"),
        ("RadioButtonField", "TextColor"),
        ("CalendarField", "BorderColor"),
        ("TrackBarField", "BorderColor"),
        ("TextDocumentField", "TextColor"),
        ("PeriodField", "FooterBackColor"),
        ("InputField", "MultipleValuesTextColor"),
    ] {
        let item = xml_item(tag, property, "#12AB34")?;
        let record = write_record(&item)?;
        let slot = form_slots::property(tag, property).unwrap().path().unwrap();
        assert_eq!(at(&record, slot)?, "{3,0,{3451666}}", "{tag}.{property}");
        let xml = export_record(&record)?;
        assert_eq!(
            xml.matches(&format!("<{property}>#12AB34</{property}>"))
                .count(),
            1,
            "{tag}.{property}: {xml}"
        );
    }
    Ok(())
}

fn check_field_colour(tag: &str, property: &str, option: usize) -> Result<()> {
    let mut expected = write_record(&xml_item(tag, property, "#000000")?)?;
    let fields = scan_braced_fields(&expected, 0)?;
    let options = scan_braced_fields(&expected, fields[39].start)?;
    let range = options[option].clone();
    assert_eq!(&expected[range.clone()], "{3,0,{0}}");
    expected.replace_range(range, "{3,0,{3451666}}");
    let record = write_record(&xml_item(tag, property, "#12AB34")?)?;
    assert_eq!(record, expected, "{tag}.{property}");
    Ok(())
}

#[test]
fn checkbox_border_colour() -> Result<()> {
    check_field_colour("CheckBoxField", "BorderColor", 2)
}

#[test]
fn checkbox_background_colour() -> Result<()> {
    check_field_colour("CheckBoxField", "BackColor", 3)
}

#[test]
fn checkbox_text_colour() -> Result<()> {
    check_field_colour("CheckBoxField", "TextColor", 6)
}

#[test]
fn radio_button_border_colour() -> Result<()> {
    check_field_colour("RadioButtonField", "BorderColor", 5)
}

#[test]
fn radio_button_background_colour() -> Result<()> {
    check_field_colour("RadioButtonField", "BackColor", 8)
}

#[test]
fn radio_button_text_colour() -> Result<()> {
    check_field_colour("RadioButtonField", "TextColor", 3)
}

#[test]
fn measured_field_values_round_trip() -> Result<()> {
    for (tag, property, value) in [
        ("InputField", "AutoCellHeight", "true"),
        ("InputField", "MultipleValuesHyperlink", "false"),
        ("InputField", "MultipleValuePictureSize", "Large"),
        ("InputField", "MultipleValuePictureShape", "Square"),
        ("InputField", "SpecialTextInputMode", "URL"),
        ("InputField", "AutoCapitalizationOnTextInput", "Words"),
        ("InputField", "OnScreenKeyboardReturnKeyText", "Search"),
        ("InputField", "AutofillHint", "PostalCode"),
        ("SearchControlAddition", "GroupHorizontalAlign", "Center"),
        ("SearchStringAddition", "GroupHorizontalAlign", "Center"),
        ("ViewStatusAddition", "GroupHorizontalAlign", "Center"),
        ("ViewStatusAddition", "HorizontalLocation", "Right"),
        ("SearchControlAddition", "PlacementArea", "mainCmdsRight"),
        ("PlannerField", "HorizontalStretch", "false"),
        ("PlannerField", "VerticalStretch", "false"),
        ("PictureField", "PictureSize", "Tile"),
        ("PictureField", "PictureSize", "RealSizeIgnoreScale"),
        (
            "SpreadSheetDocumentField",
            "DrawingSelectionShowMode",
            "DontShow",
        ),
        (
            "SpreadSheetDocumentField",
            "SelectionShowMode",
            "WhenMultipleCellsSelectedWhenActive",
        ),
        (
            "PeriodField",
            "OnMainServerUnavalableBehavior",
            "MakeDisable",
        ),
        ("PeriodField", "HeaderHorizontalAlign", "Center"),
        ("PeriodField", "HeaderHorizontalAlign", "Auto"),
        ("PeriodField", "WarningOnEditRepresentation", "Show"),
        ("PeriodField", "WarningOnEditRepresentation", "DontShow"),
        ("PeriodField", "AutoCellHeight", "true"),
        ("PeriodField", "CellHyperlink", "true"),
        ("PeriodField", "ShowInHeader", "false"),
        ("PeriodField", "ShowInFooter", "false"),
        ("PeriodField", "FixingInTable", "Left"),
        ("PeriodField", "EditMode", "EnterOnInput"),
        ("PeriodField", "MinWidth", "2"),
    ] {
        let item = xml_item(tag, property, value)?;
        let record = write_record(&item)?;
        let rule = form_slots::property(tag, property).unwrap();
        for (i, slot) in rule.slot_access.iter().enumerate() {
            let expected = rule
                .wire_mappings
                .get(value)
                .map_or(value, |v| v[i].as_str());
            assert_eq!(at(&record, slot)?, expected, "{tag}.{property}{slot:?}");
        }
        let xml = export_record(&record)?;
        let expected = form_slots::canonical(tag, property, value);
        assert!(
            xml.contains(&format!("<{property}>{expected}</{property}>")),
            "{tag}.{property}: {xml}"
        );
    }
    Ok(())
}

#[test]
fn period_localized_properties_keep_their_own_slot() -> Result<()> {
    let text = r#"<v8:item xmlns:v8="http://v8.1c.ru/8.1/data/core"><v8:lang>en</v8:lang><v8:content>Example</v8:content></v8:item>"#;
    for property in ["Title", "ToolTip", "WarningOnEdit", "FooterText"] {
        let item = xml_item("PeriodField", property, text)?;
        let record = write_record(&item)?;
        let rule = form_slots::property("PeriodField", property).unwrap();
        assert!(
            at(&record, rule.path().unwrap())?.contains("Example"),
            "{property}"
        );
        let xml = export_record(&record)?;
        assert_eq!(xml.matches(&format!("<{property}>")).count(), 1, "{xml}");
        let section = xml
            .split_once(&format!("<{property}>"))
            .and_then(|(_, body)| body.split_once(&format!("</{property}>")));
        assert!(
            section.is_some_and(|(body, _)| body.contains("Example")),
            "{property}: {xml}"
        );
    }
    Ok(())
}

#[test]
fn extended_input_creation_leaves_auto_choice_incomplete_alone() -> Result<()> {
    let base = xml_item("InputField", "AutoCellHeight", "false")?;
    let mut expected =
        format_form_layout_new_extended_input_field_item(&base, "0", &BTreeMap::new());
    let range = scan_braced_fields(&expected, 0)?[28].clone();
    assert_eq!(&expected[range.clone()], "0");
    assert_eq!(at(&expected, &[39, 28])?, "2");
    expected.replace_range(range, "1");
    let item = xml_item("InputField", "AutoCellHeight", "true")?;
    let record = format_form_layout_new_extended_input_field_item(&item, "0", &BTreeMap::new());
    assert_eq!(record, expected);
    assert_eq!(at(&record, &[28])?, "1");
    assert_eq!(at(&record, &[39, 28])?, "2");
    Ok(())
}

#[test]
fn service_properties_on_both_sides_of_children_remain_on_the_bar() -> Result<()> {
    let form = parse_writable_form(
        br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
        <AutoCommandBar name="Bar" id="-1">
            <Width>42</Width><HorizontalAlign>Center</HorizontalAlign>
            <ChildItems><Button name="Action" id="2"/></ChildItems>
            <Height>3</Height><GroupVerticalAlign>Bottom</GroupVerticalAlign>
        </AutoCommandBar>
    </Form>"#,
    )?;
    let bar = form.auto_command_bar.as_ref().unwrap();
    assert_eq!(bar.child_items.len(), 1);
    assert_eq!(bar.child_items[0].name, "Action");
    assert!(form.child_items.is_empty());
    let payload = native_command_bar_payload(bar.horizontal_align, bar.autofill);
    let record = ibcmd_form_native::format_group_item(&ibcmd_form_native::NativeGroupItem {
        id: &bar.id,
        name: &bar.name,
        kind: 9,
        payload: &payload,
        ..ibcmd_form_native::NativeGroupItem::default()
    })
    .unwrap();
    let record = measured_slots::fill(record, bar.appearance.as_deref().unwrap(), None)?;
    assert_eq!(at(&record, &[20, 1])?, "1");
    assert_eq!(at(&record, &[12])?, "42");
    assert_eq!(at(&record, &[13])?, "3");
    assert_eq!(at(&record, &[27])?, "2");
    Ok(())
}

#[test]
fn localized_nested_bar_properties_are_written_once() -> Result<()> {
    for property in ["Title", "ToolTip"] {
        let mut record =
            ibcmd_form_native::format_group_item(&ibcmd_form_native::NativeGroupItem {
                id: "1",
                name: "Bar",
                kind: 9,
                payload: "{0,0,1}",
                ..ibcmd_form_native::NativeGroupItem::default()
            })
            .unwrap();
        let spec = form_slots::property("AutoCommandBar", property).unwrap();
        let slot = spec.path().unwrap()[0];
        let fields = scan_braced_fields(&record, 0)?;
        record.replace_range(fields[slot].clone(), r#"{1,1,{"en","Example"}}"#);
        let xml = export_record(&record)?;
        assert_eq!(xml.matches(&format!("<{property}>")).count(), 1, "{xml}");
        assert_eq!(xml.matches("Example").count(), 1, "{xml}");
    }
    Ok(())
}

#[test]
fn unchanged_multiple_values_picture_cannot_supply_a_new_binding() {
    let tag = "InputField";
    let property = "MultipleValuesPicture";
    assert!(form_slots::property(tag, property).is_none());
    let error = xml_item(tag, property, "Unresolved").unwrap_err();
    assert!(error.to_string().contains(property), "{error}");
}

#[test]
fn isolated_table_settings_require_a_declared_non_list_attribute() -> Result<()> {
    let mut item = xml_item("Table", "AutoRefresh", "true")?;
    item.data_path = Some("Rows".into());
    let form = parse_writable_form(
        br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
        <Attributes><Attribute name="Rows" id="7"><Type><v8:Type>cfg:CatalogObject.Example</v8:Type></Type></Attribute></Attributes></Form>"#,
    )?;
    let items = BTreeMap::new();
    let bag = native_table_property_bag(&item, &items, &form.attributes)?;
    assert_eq!(bag, [("5", r#"{"B",1}"#.to_string())]);
    let duplicate = [form.attributes[0].clone(), form.attributes[0].clone()];
    for attrs in [&[][..], &duplicate[..]] {
        let bag = native_table_property_bag(&item, &items, attrs)?;
        assert!(bag.iter().any(|(key, _)| *key == "20"));
    }
    Ok(())
}
