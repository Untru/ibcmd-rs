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
fn measured_root_codes_are_accepted_by_both_writer_routes() -> Result<()> {
    for property in [
        "AutoTime",
        "UsePostingMode",
        "AutoShowState",
        "ViewModeApplicationOnSetReportResult",
    ] {
        let rule = form_slots::property("Form", property).unwrap();
        for (xml, wire) in &rule.wire_mappings {
            let code = match property {
                "AutoTime" => form_auto_time_code(parse_form_auto_time_xml(xml)?),
                "UsePostingMode" => {
                    form_use_posting_mode_code(parse_form_use_posting_mode_xml(xml)?)
                }
                "AutoShowState" => form_auto_show_state_code(parse_form_auto_show_state_xml(xml)?),
                _ => form_view_mode_application_on_set_report_result_code(
                    parse_form_view_mode_application_on_set_report_result_xml(xml)?,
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
        ("RadioButtonField", "BackColor"),
        ("RadioButtonField", "BorderColor"),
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
    let item = xml_item("InputField", "AutoCellHeight", "true")?;
    let record = format_form_layout_new_extended_input_field_item(&item, "0", &BTreeMap::new());
    assert_eq!(at(&record, &[28])?, "1");
    assert_eq!(at(&record, &[39, 28])?, "2");
    Ok(())
}

#[test]
fn long_button_patches_both_codes_with_and_without_the_prefix() -> Result<()> {
    use ibcmd_form_native::{NativeButtonItem, format_button_item};
    for name in ["Type", "LocationInCommandBar"] {
        let spec = form_slots::property("Button", name).unwrap();
        for (xml, codes) in &spec.wire_mappings {
            let item = xml_item("Button", name, xml)?;
            for functional_options in [None, Some("{0}")] {
                let mut record = format_button_item(&NativeButtonItem {
                    id: "1",
                    name: &item.name,
                    functional_options,
                    ..NativeButtonItem::default()
                })
                .unwrap();
                let fields = scan_braced_fields(&record, 0)?;
                let mut edits = Vec::new();
                assert!(!measured_slots::patch_button_scalars(
                    "34", &fields, &item, &mut edits
                )?);
                assert!(measured_slots::patch_button_scalars(
                    "31", &fields, &item, &mut edits
                )?);
                assert_eq!(edits.len(), 2, "Button.{name}={xml}");
                edits.sort_by_key(|(range, _)| range.start);
                for (range, code) in edits.into_iter().rev() {
                    record.replace_range(range, &code);
                }
                for (path, code) in spec.slot_access.iter().zip(codes) {
                    let index = path[0] + usize::from(functional_options.is_some());
                    assert_eq!(at(&record, &[index])?, code.as_str(), "Button.{name}={xml}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn full_table_flags_do_not_patch_unrelated_keys_or_the_empty_picture_string() -> Result<()> {
    let mut item = xml_item("Table", "DefaultItem", "true")?;
    item.use_alternation_row_color = Some(true);
    item.restore_current_row = Some(false);
    item.row_picture_data_path = Some("Rows.Icon".into());
    item.resolved_row_picture = Some("{1,{3}}".into());

    for (name, value) in [
        ("Representation", "Tree"),
        ("CommandBarLocation", "Top"),
        ("RowSelectionMode", "Row"),
        ("EnableDrag", "true"),
        ("EnableStartDrag", "true"),
        ("SkipOnInput", "true"),
        ("RefreshRequest", "PullFromBottom"),
    ] {
        item.scalars.insert(name.into(), value.into());
    }
    let patch = |fields: &[&str], item: &FormXmlChildItem| -> Result<String> {
        let mut record = format!("{{{}}}", fields.join(","));
        let mut edits = Vec::new();
        let full = patch_table_measured_properties(
            &record,
            &scan_braced_fields(&record, 0)?,
            item,
            &mut edits,
        )?;
        assert_eq!(edits.len(), if full { 11 } else { 4 });
        edits.sort_by_key(|(range, _)| range.start);
        for (range, value) in edits.into_iter().rev() {
            record.replace_range(range, &value);
        }
        Ok(record)
    };

    let mut fields = vec!["0"; 107];
    fields[0] = "55";
    fields[5] = r#""Rows""#;
    fields[19] = "10";
    fields[20] = "10";
    fields[43] = "{0}";
    fields[54..63].copy_from_slice(&[
        "4",
        "9",
        r#"{"B",1}"#,
        "11",
        r#"{"B",0}"#,
        "12",
        r#"{"B",1}"#,
        "19",
        r#"{"S",""}"#,
    ]);
    let full = patch(&fields, &item)?;
    for (slot, value) in [
        (3, "2"),
        (8, "2"),
        (12, "0"),
        (18, "0"),
        (24, "0"),
        (25, "1"),
        (26, "0"),
        (29, "0"),
        (52, "1"),
        (53, "1"),
        (77, "1"),
        (91, "2"),
        (16, "1"),
        (36, "1"),
        (43, "{1,{3}}"),
        (56, r#"{"B",0}"#),
        (58, r#"{"B",0}"#),
        (60, r#"{"B",1}"#),
        (62, r#"{"S",""}"#),
    ] {
        assert_eq!(at(&full, &[slot])?, value, "slot {slot}");
    }
    let mut short = fields[..49].to_vec();
    short.extend([
        "4",
        "9",
        r#"{"B",0}"#,
        "11",
        r#"{"B",0}"#,
        "12",
        r#"{"B",1}"#,
        "19",
        r#"{"S",""}"#,
    ]);
    assert!(patch(&short, &item).is_err());
    item.scalars.remove("RefreshRequest");
    let short = patch(&short, &item)?;
    assert!(short.ends_with(r#",4,9,{"B",1},11,{"B",1},12,{"B",0},19,{"S","Rows.Icon"}}"#));
    assert_eq!(at(&short, &[43])?, "{0}");
    Ok(())
}

#[test]
fn explicit_restore_false_creates_a_typed_pair_and_preserves_the_suffix() -> Result<()> {
    let item = xml_item("Table", "RestoreCurrentRow", "false")?;
    let mut fields = vec!["0"; 99];
    fields[0] = "55";
    fields[5] = r#""Rows""#;
    fields[55] = "{0}";
    let mut record = format!("{{{}}}", fields.join(","));
    let mut edits = Vec::new();
    assert!(patch_table_measured_properties(
        &record,
        &scan_braced_fields(&record, 0)?,
        &item,
        &mut edits
    )?);
    edits.sort_by_key(|(range, _)| range.start);
    for (range, value) in edits.into_iter().rev() {
        record.replace_range(range, &value);
    }
    assert_eq!(at(&record, &[54])?, "1");
    assert_eq!(at(&record, &[55])?, "9");
    assert_eq!(at(&record, &[56])?, r#"{"B",0}"#);
    assert_eq!(at(&record, &[57])?, "{0}");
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
    let error = pack_form_template(String::new(), Some(&form), None, None, None).unwrap_err();
    assert!(
        error.to_string().contains("cannot patch AutoCommandBar."),
        "{error}"
    );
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
fn reject_unknown_stored_tables_before_editing() -> Result<()> {
    let item = xml_item("Table", "EnableStartDrag", "true")?;
    for wrapper in ["54", "73", "55"] {
        let mut fields = vec!["0"; 99];
        fields[0] = wrapper;
        fields[5] = r#""Rows""#;
        fields[26] = "1";
        fields[54] = if wrapper == "55" { "invalid" } else { "0" };
        let text = format!("{{{}}}", fields.join(","));
        let ranges = scan_braced_fields(&text, 0)?;
        assert_eq!(
            form_layout_child_item_tag(wrapper, &text, &ranges),
            Some("Table")
        );
        assert_eq!(
            form_layout_child_item_name_range(&text, wrapper, &ranges),
            Some(ranges[5].clone())
        );
        let mut edits = Vec::new();
        assert!(
            patch_table_measured_properties(&text, &ranges, &item, &mut edits).is_err(),
            "wrapper {wrapper}"
        );
        assert!(edits.is_empty());
    }
    Ok(())
}

#[test]
fn refused_overlays_report_the_unapplied_property() -> Result<()> {
    for (tag, name, value) in [
        ("InputField", "MinWidth", "2"),
        ("ColumnGroup", "HeaderDataPath", "Rows"),
        ("PeriodField", "FooterDataPath", "Rows"),
        ("ChartField", "FooterBackColor", "web:AliceBlue"),
        ("AutoCommandBar", "Width", "10"),
        ("Button", "PlacementArea", "autoCmds"),
        ("Table", "OnMainServerUnavalableBehavior", "MakeDisable"),
    ] {
        let item = xml_item(tag, name, value)?;
        let error = measured_slots::check_patch(&item, false).unwrap_err();
        assert!(error.to_string().contains(name), "{error}");
    }
    Ok(())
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
