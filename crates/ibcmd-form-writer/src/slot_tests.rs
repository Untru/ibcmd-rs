//! Managed-form writer, storage and XML reader regressions.
use super::*;
use ibcmd_schema::form_slots;

pub(super) fn xml_item(tag: &str, property: &str, value: &str) -> Result<FormXmlChildItem> {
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

pub(super) fn write_record(item: &FormXmlChildItem) -> Result<String> {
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
    let patched = patch(&short, &item)?;
    assert!(patched.ends_with(r#",4,9,{"B",1},11,{"B",1},12,{"B",0},19,{"S","Rows.Icon"}}"#));
    assert_eq!(at(&patched, &[43])?, "{0}");
    short.push("{1}");
    assert!(patch(&short, &item).is_err());
    *short.last_mut().unwrap() = "{0}";
    assert!(patch(&short, &item)?.ends_with(r#",19,{"S","Rows.Icon"},{0}}"#));
    short.push("{0}");
    assert!(patch(&short, &item).is_err());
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
    let error =
        measured_slots::overlay(&mut "{59,0}".to_string(), &form, None, None, true).unwrap_err();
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
    ] {
        let item = xml_item(tag, name, value)?;
        let form = FormXmlBodyProperties {
            child_items: vec![item],
            ..Default::default()
        };
        let error = measured_slots::overlay(&mut "{59,0}".to_string(), &form, None, None, true)
            .unwrap_err();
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

fn overlay_group_table(table: &str, properties: &str) -> Result<String> {
    overlay_in_group(table, properties, false)
}

fn overlay_in_group(table: &str, properties: &str, shifted: bool) -> Result<String> {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let (condition, tooltip) = if shifted {
        (r#"1,{0,{0,{"B",0},0}}"#, "1,{0}")
    } else {
        ("0", "0")
    };
    let group = format!(
        r#"{{22,{{1,{uuid}}},0,0,{condition},5,"Group",{{1,0}},{{1,0}},0,1,0,0,0,2,2,{{3,4,{{0}}}},{{7,3,0,1,100}},{{0,0,0}},1,{{29,0,0,0,0,{{0}},{{1,0}},{{"Pattern"}},"",{{3,4,{{0}}}},0,0,0,1,{{1,0}},0,0,3,3,2,0,1,0,{{3,4,{{0}}}},0,2,0,0,0}},1,{uuid},{table},1,0,{tooltip},0,3,3,0}}"#
    );
    let plain = format!(r#"{{4,{{59,1,{uuid},{group}}},"Module",{{0}}}}"#);
    let xml = format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems>
        <UsualGroup name="Group" id="1"><ChildItems><Table name="Rows" id="2">{properties}</Table>
        </ChildItems></UsualGroup></ChildItems></Form>"#
    );
    let props = adopted_form::parse_template_form(xml.as_bytes())?;
    let packed = pack_form_template(plain, Some(&props), None, None, None, Some(xml.as_bytes()))?;
    let text = String::from_utf8(inflate_raw(&packed.blob)?)?;
    assert_eq!(at(&text, &[1, 1])?, "1");
    Ok(at(&text, &[1, 3, 23 + usize::from(shifted)])?.to_owned())
}

#[test]
fn nested_table_templates_use_only_their_own_slots() -> Result<()> {
    let short = r#"{73,{2,11111111-1111-4111-8111-111111111111},0,1,0,"Rows",0,0,0,{1,0},0}"#;
    let defaults = "<RefreshRequest>None</RefreshRequest><MinWidth>0</MinWidth>";
    assert_eq!(overlay_group_table(short, defaults)?, short);
    let patched = overlay_group_table(short, "<Representation>List</Representation>")?;
    assert_eq!(at(&patched, &[8])?, "1");
    assert_eq!(at(&patched, &[10])?, "0");
    for (name, value) in [
        ("EnableDrag", "true"),
        ("OnMainServerUnavalableBehavior", "MakeDisable"),
    ] {
        let xml = format!("<{name}>{value}</{name}>");
        let error = overlay_group_table(short, &xml).unwrap_err();
        for part in ["Rows", name, "73"] {
            assert!(format!("{error:#}").contains(part), "{error:#}");
        }
    }

    let mut fields = vec!["0"; 52];
    fields[0] = "55";
    fields[1] = "{2,11111111-1111-4111-8111-111111111111}";
    fields[5] = r#""Rows""#;
    fields[49..].copy_from_slice(&["1", "20", r#"{"B",1}"#]);
    let record = format!("{{{}}}", fields.join(","));
    assert!(overlay_group_table(&record, "<AutoRefreshPeriod>97</AutoRefreshPeriod>").is_err());
    let patched = overlay_group_table(
        &record,
        "<AllowGettingCurrentRowURL>false</AllowGettingCurrentRowURL>",
    )?;
    assert_eq!(at(&patched, &[51])?, r#"{"B",0}"#);
    Ok(())
}

#[test]
fn nested_list_tables_keep_their_own_suffix_and_prefix() -> Result<()> {
    for (wrapper, length) in [("54", 100), ("55", 101)] {
        for prefix in [false, true] {
            let mut fields = vec!["0"; length];
            fields[0] = wrapper;
            fields[1] = "{2,11111111-1111-4111-8111-111111111111}";
            fields[5] = r#""Rows""#;
            fields[54..57].copy_from_slice(&["1", "20", r#"{"B",1}"#]);
            if prefix {
                fields[4] = "1";
                fields.insert(5, r#"{0,{0,{"B",0},0}}"#);
            }
            let original = format!("{{{}}}", fields.join(","));
            let xml = "<RefreshRequest>PullFromTop</RefreshRequest><AllowGettingCurrentRowURL>false</AllowGettingCurrentRowURL>";
            let edited = overlay_in_group(&original, xml, prefix)?;
            let offset = usize::from(prefix);
            fields[56 + offset] = r#"{"B",0}"#;
            fields[85 + offset] = "1";
            assert_eq!(edited, format!("{{{}}}", fields.join(",")));
            assert_eq!(overlay_in_group(&edited, xml, prefix)?, edited);
            if wrapper == "54" {
                let unchanged =
                    "<OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>";
                assert_eq!(overlay_in_group(&edited, unchanged, prefix)?, edited);
                let change = unchanged.replace("Auto", "MakeDisable");
                let error = overlay_in_group(&edited, &change, prefix).unwrap_err();
                for part in ["54", "Rows", "OnMainServerUnavalableBehavior"] {
                    assert!(format!("{error:#}").contains(part), "{error:#}");
                }
            }
        }
    }
    Ok(())
}

pub(super) fn overlay_field(
    record: &str,
    tag: &str,
    property: &str,
    nested: bool,
) -> Result<String> {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let field = format!(r#"<{tag} name="Control" id="1">{property}</{tag}>"#);
    let (stored, requested) = if nested {
        (
            format!(r#"{{73,{{7,{uuid}}},0,1,0,"Rows",0,0,0,{{1,0}},1,{uuid},{record}}}"#),
            format!(r#"<Table name="Rows" id="7"><ChildItems>{field}</ChildItems></Table>"#),
        )
    } else {
        (record.to_owned(), field)
    };
    let plain = format!(r#"{{4,{{59,1,{uuid},{stored}}},"Module",{{0}}}}"#);
    let xml = format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><ChildItems>{requested}</ChildItems></Form>"#
    );
    let props = adopted_form::parse_template_form(xml.as_bytes())?;
    let packed = pack_form_template(plain, Some(&props), None, None, None, Some(xml.as_bytes()))?;
    let text = String::from_utf8(inflate_raw(&packed.blob)?)?;
    let child = at(&text, &[1, 3])?;
    Ok(if nested { at(child, &[12])? } else { child }.to_owned())
}

#[test]
fn source_checkbox_keeps_its_placeholder_when_patching_the_title_and_header() -> Result<()> {
    let tag = "CheckBoxField";
    let item = xml_item(tag, "ShowInHeader", "true")?;
    let record =
        format_form_layout_new_checkbox_field_item(&item, "11111111-1111-4111-8111-111111111111");
    let title =
        r#"<Title><v8:item><v8:lang>en</v8:lang><v8:content>Active</v8:content></v8:item></Title>"#;
    let hide = "<ShowInHeader>false</ShowInHeader>";
    let unknown = record.replacen("{1,0}", "{1,1}", 1);
    assert!(overlay_field(&unknown, tag, hide, false).is_err());
    for nested in [false, true] {
        let edited = overlay_field(&record, tag, &format!("{title}{hide}"), nested)?;
        assert_eq!(at(&edited, &[9])?, "{1,0}");
        assert_eq!(at(&edited, &[10])?, r#"{1,"en","Active"}"#);
        assert_eq!(at(&edited, &[20])?, "{1,0}");
        assert_eq!(at(&edited, &[21])?, "0");
        let xml = export_record(&edited)?;
        assert!(xml.contains("<v8:content>Active</v8:content>"), "{xml}");
        assert!(xml.contains(hide), "{xml}");
        let reset = overlay_field(&edited, tag, "<ShowInHeader>true</ShowInHeader>", nested)?;
        assert_eq!(at(&reset, &[21])?, "1");
        assert!(!export_record(&reset)?.contains("<ShowInHeader>"));
    }
    Ok(())
}

#[test]
fn overlay_checks_the_stored_input_options_before_refusing() -> Result<()> {
    let tag = "InputField";
    let property = "AutoCorrectionOnTextInput";
    let original = write_record(&xml_item(tag, property, "Use")?)?;
    let unchanged = "<AutoCorrectionOnTextInput>Use</AutoCorrectionOnTextInput>";
    assert_eq!(overlay_field(&original, tag, unchanged, false)?, original);
    let reset = "<AutoCorrectionOnTextInput>Auto</AutoCorrectionOnTextInput>";
    let edited = overlay_field(&original, tag, reset, false)?;
    assert_eq!(at(&edited, &[39, 57])?, "0");
    let inactive = "<MultipleValuePictureSize>Auto</MultipleValuePictureSize>";
    assert_eq!(overlay_field(&original, tag, inactive, false)?, original);
    let short = r#"{48,{1,11111111-1111-4111-8111-111111111111},0,0,0,2,"Control",1,0,{1,0}}"#;
    let error = overlay_field(short, tag, unchanged, false).unwrap_err();
    for part in [tag, property, "Control", "48"] {
        assert!(format!("{error:#}").contains(part), "{error:#}");
    }
    Ok(())
}

#[test]
fn overlay_writes_shared_headers_even_on_skipped_children() -> Result<()> {
    for (tag, nested) in [
        ("DendrogramField", false),
        ("RadioButtonField", true),
        ("ChartField", true),
    ] {
        let record = write_record(&xml_item(tag, "EditMode", "Directly")?)?;
        let xml = r#"<EditMode>EnterOnInput</EditMode><FooterText><v8:item><v8:lang>en</v8:lang><v8:content>Sum</v8:content></v8:item></FooterText>"#;
        let edited = overlay_field(&record, tag, xml, nested)?;
        assert_eq!(at(&edited, &[26])?, "2", "{tag}");
        assert_eq!(at(&edited, &[19])?, r#"{1,1,{"en","Sum"}}"#, "{tag}");
        assert_eq!(overlay_field(&edited, tag, xml, nested)?, edited);
        if tag == "ChartField" {
            let resized = overlay_field(&edited, tag, "<Width>51</Width>", nested)?;
            assert_eq!(at(&resized, &[39, 1])?, "51");
            assert_eq!(at(&resized, &[19])?, at(&edited, &[19])?);
        }
    }
    Ok(())
}

#[test]
fn overlay_changes_both_selection_codes_of_a_nested_spreadsheet() -> Result<()> {
    let tag = "SpreadSheetDocumentField";
    let initial = write_record(&xml_item(tag, "SelectionShowMode", "WhenActive")?)?;
    let xml = "<SelectionShowMode>WhenMultipleCellsSelectedWhenActive</SelectionShowMode>";
    let edited = overlay_field(&initial, tag, xml, true)?;
    assert_eq!(at(&edited, &[39, 11])?, "1");
    assert_eq!(at(&edited, &[39, 30])?, "4");
    Ok(())
}

#[test]
fn compact_group_fifth_child_is_not_an_options_tuple() -> Result<()> {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let children = (2..=6)
        .map(|id| format!(r#",{uuid},{{48,{{{id},{uuid}}},0,0,0,2,"F{id}",1,0,{{1,0}}}}"#))
        .collect::<String>();
    let group = format!(r#"{{22,{{1,{uuid}}},0,0,0,5,"Control",{{1,0}},0,1,5{children}}}"#);
    let xml = |ids: Range<u32>| {
        let items = ids
            .map(|id| format!(r#"<InputField name="F{id}" id="{id}"/>"#))
            .collect::<String>();
        format!("<ChildItems>{items}</ChildItems>")
    };
    let patch = |items: &str| overlay_field(&group, "UsualGroup", items, false);
    assert_eq!(patch(&xml(2..7))?, group);
    let renamed = patch(&xml(2..7).replace("F6", "Last"))?;
    assert_eq!(renamed, group.replace("F6", "Last"));
    let more = patch(&xml(2..8))?;
    assert_eq!(at(&more, &[10])?, "6");
    assert_eq!(at(&more, &[22, 6])?, r#""F7""#);
    let less = patch(&xml(2..6))?;
    assert_eq!(at(&less, &[10])?, "4");
    assert!(!less.contains("F6"));
    Ok(())
}
