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
    measured_slots::overlay(&mut layout, &props, None, None)?;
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
