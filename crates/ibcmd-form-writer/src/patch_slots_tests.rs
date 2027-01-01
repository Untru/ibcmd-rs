use super::slot_tests::{at, overlay_field, write_record, xml_item};
use super::*;

#[test]
fn stored_group_uses_three_group_codes_and_keeps_the_tooltip() -> Result<()> {
    let tag = "UsualGroup";
    let mut item = xml_item(tag, "Group", "Horizontal")?;
    item.child_items.clear();
    let mut record = write_record(&item)?;
    let tip = r#"{1,1,{"en","Keep me"}}"#;
    replace_braced_field(&mut record, 8, tip)?;
    for nested in [false, true] {
        let same = overlay_field(&record, tag, "<Group>Horizontal</Group>", nested)?;
        assert_eq!(same, record);
        let edited = overlay_field(&record, tag, "<Group>Vertical</Group>", nested)?;
        let mut expected = record.clone();
        let mut options = at(&record, &[20])?.to_owned();
        for slot in [1, 22, 27] {
            replace_braced_field(&mut options, slot, "0")?;
        }
        replace_braced_field(&mut expected, 20, &options)?;
        assert_eq!(edited, expected);
        assert_eq!(at(&edited, &[8])?, tip);
    }
    let invalid = record.replacen("{29,", "{99,", 1);
    assert!(overlay_field(&invalid, tag, "<Group>Vertical</Group>", false).is_err());
    let mut malformed = record;
    replace_braced_field(&mut malformed, 8, "0")?;
    replace_braced_field(&mut malformed, 10, "0")?;
    assert!(overlay_field(&malformed, tag, "<Group>Horizontal</Group>", false).is_err());
    Ok(())
}

#[test]
fn text_document_dimensions_leave_the_header_intact() -> Result<()> {
    let tag = "TextDocumentField";
    let original = write_record(&xml_item(tag, "Width", "42")?)?;
    let mut expected = original.clone();
    let mut options = at(&original, &[39])?.to_owned();
    replace_braced_field(&mut options, 2, "17")?;
    replace_braced_field(&mut expected, 39, &options)?;
    let xml = "<Width>42</Width><Height>17</Height>";
    for nested in [false, true] {
        assert_eq!(overlay_field(&original, tag, xml, nested)?, expected);
        assert_eq!(overlay_field(&expected, tag, xml, nested)?, expected);
    }
    Ok(())
}

#[test]
fn shifted_field_keeps_its_name_and_tooltip_when_rebinding() -> Result<()> {
    let tag = "InputField";
    let original = write_record(&xml_item(tag, "TitleLocation", "Left")?)?;
    let mut record = original.replacen(",0,0,0,2,", r#",0,0,1,{0,{0,{"B",0},0}},2,"#, 1);
    assert_eq!(at(&record, &[7])?, r#""Control""#);
    let tip = r#"{1,1,{"en","Keep me"}}"#;
    replace_braced_field(&mut record, 11, tip)?;
    let xml = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
        <ChildItems><InputField name="Control" id="1"><TitleLocation>Right</TitleLocation>
        <DataPath>New</DataPath></InputField></ChildItems>
        <Attributes><Attribute name="New" id="8"/></Attributes></Form>"#;
    let props = adopted_form::parse_template_form(xml.as_bytes())?;
    let mut layout = record.clone();
    patch_form_layout_child_items(&mut layout, &props, &BTreeMap::new(), None, false)?;
    measured_slots::overlay(&mut layout, &props, None, None, true)?;
    replace_braced_field(&mut record, 8, "4")?;
    replace_braced_field(&mut record, 12, "{1,{8}}")?;
    assert_eq!(layout, record);
    Ok(())
}

#[test]
fn stored_addition_is_matched_without_appending_a_compact_copy() -> Result<()> {
    for tag in [
        "SearchStringAddition",
        "SearchControlAddition",
        "ViewStatusAddition",
    ] {
        let item = xml_item(tag, "Width", "42")?;
        let record = write_record(&item)?;
        assert_eq!(at(&record, &[0])?, "5");
        for nested in [false, true] {
            let uuid = "11111111-1111-4111-8111-111111111111";
            let stored = if nested {
                format!(r#"{{22,{{7,{uuid}}},0,0,0,5,"Group",{{1,0}},0,1,1,{uuid},{record}}}"#)
            } else {
                record.clone()
            };
            let child = format!(r#"<{tag} name="Control" id="1"/>"#);
            let requested = if nested {
                format!(
                    r#"<UsualGroup name="Group" id="7"><ChildItems>{child}</ChildItems></UsualGroup>"#
                )
            } else {
                child
            };
            let xml = format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems>{requested}</ChildItems></Form>"#
            );
            let props = adopted_form::parse_template_form(xml.as_bytes())?;
            let mut layout = format!("{{59,1,{uuid},{stored}}}");
            let original = layout.clone();
            patch_form_layout_child_items(&mut layout, &props, &BTreeMap::new(), None, true)?;
            assert_eq!(layout, original);
        }
    }
    Ok(())
}

#[test]
fn unresolved_appearance_keeps_the_stored_reference_and_checks_the_rest() -> Result<()> {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let tag = "InputField";
    let mut full = write_record(&xml_item(tag, "Width", "42")?)?;
    let picture = format!(r#"{{4,1,{{0,{uuid}}},"",-1,-1,1,0,""}}"#);
    let font = format!("{{7,2,0,{{0,{uuid}}},1,100}}");
    let color = format!("{{3,3,{{0,{uuid}}}}}");
    for slot in [29, 30] {
        replace_braced_field(&mut full, slot, &picture)?;
    }
    for slot in [32, 36] {
        replace_braced_field(&mut full, slot, &font)?;
    }
    for slot in [31, 33, 34, 35] {
        replace_braced_field(&mut full, slot, &color)?;
    }
    let xml = |name: &str| {
        if name.ends_with("Picture") {
            format!(
                r#"<{name} xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"><xr:Ref>CommonPicture.Icon</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></{name}>"#
            )
        } else if name.ends_with("Font") {
            format!(r#"<{name} ref="style:Custom" kind="StyleItem"/>"#)
        } else {
            format!("<{name}>style:Custom</{name}>")
        }
    };
    for name in [
        "HeaderPicture",
        "FooterPicture",
        "TitleFont",
        "FooterFont",
        "TitleTextColor",
        "TitleBackColor",
        "FooterTextColor",
        "FooterBackColor",
    ] {
        let property = xml(name);
        assert_eq!(overlay_field(&full, tag, &property, true)?, full, "{name}");
        let empty = write_record(&xml_item(tag, "Width", "42")?)?;
        assert!(
            overlay_field(&empty, tag, &property, true).is_err(),
            "{name}"
        );
    }
    let changed = xml("TitleFont").replace("/>", r#" bold="true"/>"#);
    assert!(overlay_field(&full, tag, &changed, false).is_err());
    let changed = xml("HeaderPicture").replace("true", "false");
    assert!(overlay_field(&full, tag, &changed, false).is_err());
    Ok(())
}

#[test]
fn readback_rejects_collateral_changes_before_packing() -> Result<()> {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let item = xml_item("InputField", "Width", "42")?;
    let original = write_record(&item)?;
    let body = |field: &str| format!(r#"{{4,{{59,1,{uuid},{field}}},"Module",{{0}}}}"#);
    let request = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
        <ChildItems><InputField name="Control" id="1"><Width>65</Width></InputField></ChildItems></Form>"#;
    let old = body(&original);
    let edited = overlay_field(&original, "InputField", "<Width>65</Width>", false)?;
    assert_ne!(edited, original);
    let valid = body(&edited);
    let check = |after: &str| patch_guard::verify(&old, after, request, None);
    check(&valid)?;
    let mut damaged = edited.clone();
    replace_braced_field(&mut damaged, 10, r#"{1,1,{"en","Unexpected"}}"#)?;
    assert!(check(&body(&damaged)).is_err());
    assert!(check(&valid.replace("Module", "Other")).is_err());
    assert!(check(&valid.replace(r#""Module",{0}"#, r#""Module",{1}"#)).is_err());
    Ok(())
}

#[test]
fn absent_compact_members_are_not_successful_no_ops() {
    for (tag, record, property) in [
        (
            "UsualGroup",
            r#"{22,{1,11111111-1111-4111-8111-111111111111},0,0,0,5,"Control",{1,0},0,1,0}"#,
            "<Behavior>PopUp</Behavior>",
        ),
        (
            "InputField",
            r#"{48,{1,11111111-1111-4111-8111-111111111111},0,0,0,2,"Control",1,0,{1,0}}"#,
            "<Width>42</Width>",
        ),
        (
            "LabelField",
            r#"{48,{1,11111111-1111-4111-8111-111111111111},0,0,0,1,"Control",1,0,{1,0}}"#,
            "<TitleLocation>Right</TitleLocation>",
        ),
        (
            "Button",
            r#"{34,{1,11111111-1111-4111-8111-111111111111},0,0,0,"Control",{1,0},0,{0},{0}}"#,
            "<ShowTitle>false</ShowTitle>",
        ),
        (
            "Table",
            r#"{73,{1,11111111-1111-4111-8111-111111111111},0,1,0,"Control",0,0,0,{1,0},0}"#,
            "<Width>42</Width>",
        ),
    ] {
        for nested in [false, true] {
            assert!(
                overlay_field(record, tag, property, nested).is_err(),
                "{tag} {property}"
            );
        }
    }
}

#[test]
fn a_short_input_option_tuple_cannot_store_a_maximum_height() -> Result<()> {
    let item = xml_item("InputField", "Width", "42")?;
    let field = format_form_layout_new_input_field_item(
        &item,
        "11111111-1111-4111-8111-111111111111",
        &BTreeMap::new(),
    );
    let options = patch_slots::values(at(&field, &[39])?)?;
    assert_eq!(options.len(), 54);
    let unknown = field.replacen("{38,", "{99,", 1);
    let location = "<TitleLocation>Right</TitleLocation>";
    assert!(overlay_field(&unknown, "InputField", location, false).is_err());
    for count in [51, 53] {
        let mut short = field.clone();
        let truncated = format!("{{{}}}", options[..count].join(","));
        replace_braced_field(&mut short, 39, &truncated)?;
        assert_eq!(
            overlay_field(&short, "InputField", "<Width>42</Width>", false)?,
            short
        );
        assert!(overlay_field(&short, "InputField", "<MaxHeight>91</MaxHeight>", false).is_err());
    }
    Ok(())
}

#[test]
fn unrecognized_xml_is_checked_even_if_the_model_skips_it() -> Result<()> {
    let body = r#"{4,{59,0},"Module",{0}}"#;
    let xml = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><Unmeasured>1</Unmeasured></Form>"#;
    assert!(patch_guard::verify(body, body, xml, None).is_err());
    let unknown = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><UnknownControl name="Control"/></ChildItems></Form>"#;
    assert!(patch_guard::verify(body, body, unknown, None).is_err());
    let tag = "InputField";
    let record = write_record(&xml_item(tag, "Width", "42")?)?;
    for property in [
        "<Unmeasured>1</Unmeasured>",
        "<Width>43</Width><Unmeasured/>",
    ] {
        assert!(overlay_field(&record, tag, property, false).is_err());
    }
    Ok(())
}
