use ibcmd_form_writer::{compile_native_form_body_through, parse_form_xml_body_properties};

const MISSING: [(&str, &str, &str); 10] = [
    ("CalendarField", "CalendarNavigation", "false"),
    ("CalendarField", "EnableStartDrag", "true"),
    ("FormattedDocumentField", "Output", "Disable"),
    ("InputField", "AllowMultipleValuesDuplicates", "false"),
    ("ProgressBarField", "Orientation", "Vertical"),
    ("ProgressBarField", "VerticalStretch", "true"),
    ("TextDocumentField", "Output", "Disable"),
    ("TrackBarField", "AutoMaxHeight", "false"),
    ("TrackBarField", "Orientation", "Vertical"),
    ("TrackBarField", "VerticalStretch", "true"),
];

fn form(field: &str, property: &str) -> String {
    format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
            <AutoCommandBar name="FormCommandBar" id="-1"/>
            <ChildItems>
                <{field} name="Probe" id="1">
                    {property}
                    <ContextMenu name="Menu" id="2"/>
                    <ExtendedTooltip name="Tip" id="3"/>
                </{field}>
            </ChildItems>
            <Attributes/>
        </Form>"#
    )
}

#[test]
fn never_publish_a_form_silently_missing_a_field_property() {
    for (field, key, value) in MISSING {
        let control = form(field, "");
        compile_native_form_body_through(control.as_bytes(), None, None, None)
            .unwrap_or_else(|e| panic!("{field} control: {e:#}"));
        let scalar = format!("<{key}>{value}</{key}>");
        parse_form_xml_body_properties(form(field, &scalar).as_bytes()).unwrap();
        for child in [
            scalar,
            format!("<{key}/>"),
            format!(
                r#"<f:{key} xmlns:f="http://v8.1c.ru/8.3/xcf/logform">private-content</f:{key}>"#
            ),
        ] {
            let xml = form(field, &child);
            let result = compile_native_form_body_through(xml.as_bytes(), None, None, None);
            let Err(error) = result else {
                panic!("{field}.{key} silently lost")
            };
            let message = format!("{error:#}");
            assert!(
                message.contains(field) && message.contains(key),
                "{message}"
            );
            assert!(!message.contains("private-content"));
        }
    }
}

#[test]
fn measured_properties_on_other_owners_remain_writable() {
    for (field, child) in [
        ("InputField", "<VerticalStretch>true</VerticalStretch>"),
        ("ProgressBarField", "<AutoMaxHeight>false</AutoMaxHeight>"),
        ("CalendarField", "<ShowMonthsPanel>true</ShowMonthsPanel>"),
        (
            "TrackBarField",
            "<MarkingAppearance>BothSides</MarkingAppearance>",
        ),
    ] {
        compile_native_form_body_through(form(field, child).as_bytes(), None, None, None)
            .unwrap_or_else(|e| panic!("{field} control: {e:#}"));
    }
}

#[test]
fn incomplete_field_identity_refuses_writes_before_children_can_be_skipped() {
    for (field, key, value) in MISSING {
        for (missing, attrs) in [
            ("id", r#"name="private-content""#),
            ("name", r#"id="1""#),
            ("name", r#"name=" " id="1""#),
            ("id", r#"name="private-content" id="""#),
        ] {
            for child in [
                format!("<{field} {attrs}><{key}>{value}</{key}></{field}>"),
                format!("<{field} {attrs}/>"),
            ] {
                let original = form(field, "");
                let begin = original.find(&format!("<{field} ")).unwrap();
                let end = original.find("</ChildItems>").unwrap();
                let xml = format!("{}{}{}", &original[..begin], child, &original[end..]);
                parse_form_xml_body_properties(xml.as_bytes()).unwrap();
                let Err(error) = compile_native_form_body_through(xml.as_bytes(), None, None, None)
                else {
                    panic!("{field} without {missing} silently lost")
                };
                let message = format!("{error:#}");
                assert!(
                    message.contains(field) && message.contains(missing),
                    "{message}"
                );
                assert!(!message.contains("private-content"));
            }
        }
    }
}
