//! Keep the stored writer's input vocabulary independent of whole-form import.
use super::*;

#[test]
fn measured_root_values_are_specific_to_whole_form_writes() {
    use ibcmd_form_schema::FormRootPropertyBagSchema as Bag;

    for (name, key, uuid, value, code) in [
        (
            "AutoTime",
            Bag::DOCUMENT_AUTO_TIME_KEY,
            FORM_AUTO_TIME_UUID,
            "Last",
            "1",
        ),
        (
            "UsePostingMode",
            Bag::DOCUMENT_POSTING_MODE_KEY,
            FORM_USE_POSTING_MODE_UUID,
            "Ask",
            "2",
        ),
        (
            "AutoShowState",
            Bag::REPORT_AUTO_SHOW_STATE_KEY,
            FORM_CONVERSATIONS_REPRESENTATION_UUID,
            "Show",
            "2",
        ),
        (
            "ViewModeApplicationOnSetReportResult",
            Bag::REPORT_RESULT_APPLICATION_MODE_KEY,
            FORM_VIEW_MODE_APPLICATION_ON_SET_REPORT_RESULT_UUID,
            "Apply",
            "1",
        ),
    ] {
        let xml = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><{name}>{value}</{name}></Form>"#
        );
        let input = xml.as_bytes();
        assert!(parse_writable_form(input).is_ok(), "{name}");
        let error = adopted_form::parse_template_form_for(input, FormReadMode::Stored).unwrap_err();
        assert!(error.to_string().contains(name), "{error:#}");
        let entry = format!(r##"{{"#",{uuid},{code}}}"##);
        assert!(
            LayoutTarget::Template.admits_root_value(key, &entry),
            "{name}"
        );
        assert!(
            !LayoutTarget::Stored.admits_root_value(key, &entry),
            "{name}"
        );
    }
}

#[test]
fn new_scalar_validation_does_not_narrow_stored_input() {
    for (tag, name) in [
        ("ColumnGroup", "HeaderDataPath"),
        ("InputField", "MultipleValueDataPath"),
        ("PeriodField", "FooterDataPath"),
    ] {
        assert_eq!(FormReadMode::Stored.scalar_is_valid(tag, name, ""), None);
        assert_eq!(
            FormReadMode::Create.scalar_is_valid(tag, name, ""),
            Some(false)
        );
    }
}

fn full_table(bag: &[(&str, String)]) -> String {
    use ibcmd_form_native as native;
    let head = native::format_table_head(&native::NativeTableHead {
        id: "1",
        name: "Probe",
        row_selection_mode: Some("Row"),
        selection_mode: Some("SingleRow"),
        header: false,
        footer_height: Some("4"),
        ..Default::default()
    })
    .unwrap();
    let column = native::format_field_item(&native::NativeFieldItem {
        id: "2",
        kind: native::native_field_kind("LabelField").unwrap(),
        name: "Column",
        payload: &native::format_label_payload(&native::NativeLabelPayload::plain(false)),
        context_menu: "{0}",
        extended_tooltip: "{0}",
        ..Default::default()
    })
    .unwrap();
    let tail = native::format_table_tail(&native::NativeTableTail {
        extended_tooltip: "{0}",
        additions: ["{0}"; 3],
        ..Default::default()
    })
    .unwrap();
    native::format_table_record(
        &head,
        bag,
        "{0,1,0}",
        "{0}",
        "{0}",
        "{0}",
        &[(native_child_kind_uuid("LabelField").unwrap(), column)],
        &tail,
    )
}

fn overlay(tag: &str, record: &str, property: &str, value: &str) -> Result<String> {
    let kind = native_child_kind_uuid(tag).unwrap();
    let body = format!(r#"{{4,{{59,1,{kind},{record}}},"module",{{0}}}}"#);
    let xml = format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><{tag} name="Probe" id="1"><{property}>{value}</{property}></{tag}></ChildItems></Form>"#
    );
    let base = deflate_raw(body.as_bytes())?;
    let packed =
        pack_form_body_blob_from_form_xml_through(&base, xml.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_blob(&packed.blob)?;
    Ok(super::slot_tests::at(&parsed.layout, &[3])?.to_owned())
}

// Compare every member, including the former destination and both neighbours.
fn check_edit(
    tag: &str,
    mut record: String,
    property: &str,
    value: &str,
    slot: usize,
    before: &str,
    after: &str,
) -> Result<()> {
    let range = scan_braced_fields(&record, 0)?[slot].clone();
    assert_eq!(&record[range.clone()], before);
    let actual = overlay(tag, &record, property, value)?;
    record.replace_range(range, after);
    assert_eq!(actual, record, "{tag}.{property}");
    Ok(())
}

fn check_table(property: &str, value: &str, slot: usize, before: &str, after: &str) -> Result<()> {
    let record = full_table(&[
        ("9", r#"{"B",0}"#.to_owned()),
        ("11", r#"{"B",0}"#.to_owned()),
        ("12", r#"{"B",0}"#.to_owned()),
    ]);
    // Three keyed pairs and one column shift only the tail by eight.
    assert_eq!(scan_braced_fields(&record, 0)?.len(), 107);
    check_edit("Table", record, property, value, slot, before, after)
}

#[test]
fn table_representation_preserves_command_bar_location() -> Result<()> {
    check_table("Representation", "List", 3, "1", "0")
}

#[test]
fn table_row_selection_preserves_selection_mode() -> Result<()> {
    check_table("RowSelectionMode", "Cell", 25, "1", "0")
}

#[test]
fn table_start_drag_preserves_header() -> Result<()> {
    check_table("EnableStartDrag", "true", 52, "0", "1")
}

#[test]
fn table_drag_preserves_footer_height() -> Result<()> {
    check_table("EnableDrag", "true", 53, "0", "1")
}

#[test]
fn table_skip_on_input_follows_bag_and_column_and_preserves_autofill() -> Result<()> {
    check_table("SkipOnInput", "true", 77, "2", "1")
}

#[test]
fn table_alternation_preserves_restore_current_row() -> Result<()> {
    check_table("UseAlternationRowColor", "true", 36, "0", "1")
}

#[test]
fn table_default_item_preserves_show_root() -> Result<()> {
    check_table("DefaultItem", "true", 16, "0", "1")
}

#[test]
fn table_restore_current_row_preserves_allow_root_choice() -> Result<()> {
    check_table("RestoreCurrentRow", "true", 56, r#"{"B",0}"#, r#"{"B",1}"#)
}

#[test]
fn table_restore_current_row_does_not_require_allow_root_choice() -> Result<()> {
    let record = full_table(&[("9", r#"{"B",1}"#.to_owned())]);
    check_edit(
        "Table",
        record,
        "RestoreCurrentRow",
        "false",
        56,
        r#"{"B",1}"#,
        r#"{"B",0}"#,
    )
}

#[test]
fn prefixed_table_restore_current_row_uses_the_shifted_bag() -> Result<()> {
    let mut record = full_table(&[
        ("9", r#"{"B",0}"#.to_owned()),
        ("12", r#"{"B",0}"#.to_owned()),
    ]);
    let marker = scan_braced_fields(&record, 0)?[4].clone();
    record.replace_range(marker, r#"1,{0,{0,{"B",0},0}}"#);
    check_edit(
        "Table",
        record,
        "RestoreCurrentRow",
        "true",
        57,
        r#"{"B",0}"#,
        r#"{"B",1}"#,
    )
}

#[test]
fn missing_or_invalid_restore_current_row_never_writes_allow_root_choice() -> Result<()> {
    let missing = full_table(&[("12", r#"{"B",0}"#.to_owned())]);
    assert_eq!(
        overlay("Table", &missing, "RestoreCurrentRow", "true")?,
        missing
    );
    for mut bag in [
        vec![("9", r#"{"N",0}"#.to_owned())],
        vec![("9", r#"{"B",0,1}"#.to_owned())],
        vec![
            ("9", r#"{"B",0}"#.to_owned()),
            ("9", r#"{"B",0}"#.to_owned()),
        ],
    ] {
        bag.push(("12", r#"{"B",0}"#.to_owned()));
        let record = full_table(&bag);
        let error = overlay("Table", &record, "RestoreCurrentRow", "true").unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains("RestoreCurrentRow")
                || message.contains("duplicate Table property key 9"),
            "{message}"
        );
    }
    Ok(())
}

fn check_button(property: &str, value: &str, slot: usize, before: &str, after: &str) -> Result<()> {
    let record = ibcmd_form_native::format_button_item(&ibcmd_form_native::NativeButtonItem {
        id: "1",
        name: "Probe",
        functional_options: Some(r#"{0,{0,{"B",1},0}}"#),
        extended_tooltip: "{0}",
        ..Default::default()
    })
    .unwrap();
    assert_eq!(scan_braced_fields(&record, 0)?.len(), 53);
    check_edit("Button", record, property, value, slot, before, after)
}

#[test]
fn prefixed_button_type_preserves_prefix_and_fine_type() -> Result<()> {
    check_button("Type", "Hyperlink", 5, "0", "2")
}

#[test]
fn prefixed_button_representation_preserves_binding() -> Result<()> {
    check_button("Representation", "Picture", 11, "3", "1")
}

#[test]
fn prefixed_button_default_preserves_representation() -> Result<()> {
    check_button("DefaultButton", "true", 12, "0", "1")
}

#[test]
fn prefixed_button_skip_on_input_preserves_format() -> Result<()> {
    check_button("SkipOnInput", "true", 30, "2", "1")
}

#[test]
fn prefixed_button_location_preserves_coarse_location() -> Result<()> {
    check_button("LocationInCommandBar", "InCommandBar", 50, "0", "2")
}
