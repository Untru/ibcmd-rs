use std::collections::{BTreeMap, BTreeSet};

use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::{compile_native_form_body_through, parse_form_xml_body_properties};

const MEASURED_TEN: [(&str, &str, &str, bool); 10] = [
    ("CalendarField", "CalendarNavigation", "false", true),
    ("CalendarField", "EnableStartDrag", "true", true),
    ("FormattedDocumentField", "Output", "Disable", true),
    // `false` is the platform default (canonicalized to `{0}` and omitted on
    // export by native 8.3.27.2214 and 8.5.1.1150); `true` is stored in
    // `options[62][3]` and round-trips back to XML.
    (
        "InputField",
        "AllowMultipleValuesDuplicates",
        "false",
        false,
    ),
    ("ProgressBarField", "Orientation", "Vertical", true),
    ("ProgressBarField", "VerticalStretch", "true", true),
    ("TextDocumentField", "Output", "Disable", true),
    ("TrackBarField", "AutoMaxHeight", "false", true),
    ("TrackBarField", "Orientation", "Vertical", true),
    ("TrackBarField", "VerticalStretch", "true", true),
];

fn export_form(compiled: &str) -> String {
    let parsed = parse_form_body_plain(compiled).expect("parse compiled form body");
    let type_index = BTreeMap::new();
    let collisions = BTreeSet::new();
    let dcs = Default::default();
    let object_refs = BTreeMap::new();
    let field_types = Default::default();
    let ir_refs = Default::default();
    let ir_masters = Default::default();
    let ctx = FormParseContext::new(
        &type_index,
        &collisions,
        &dcs,
        &object_refs,
        &field_types,
        &ir_refs,
        &ir_masters,
        None,
        None,
    );
    extract_form_body_xml_from_body_timed(&parsed, &ctx, None).expect("export compiled form body")
}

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
fn document_field_border_color_survives_alongside_back_color() {
    let geometry = "<Width>42</Width><Height>8</Height>";
    let back = "<BackColor>style:FieldBackColor</BackColor>";
    let border = "<BorderColor>style:FormBackColor</BorderColor>";
    let output = "<Output>Disable</Output>";
    for field in ["FormattedDocumentField", "TextDocumentField"] {
        let compile = |color: &str| {
            let xml = form(field, &format!("{geometry}{back}{color}{output}")).replace(
                "<Form ",
                r#"<Form xmlns:style="http://v8.1c.ru/8.1/data/ui/style" "#,
            );
            compile_native_form_body_through(xml.as_bytes(), None, None, None).unwrap()
        };
        let body = compile(border);
        let exported = export_form(&body);
        for property in [
            "<Width>42</Width>",
            "<Height>8</Height>",
            back,
            output,
            border,
        ] {
            assert_eq!(
                exported.matches(property).count(),
                1,
                "{field} {property}: {exported}"
            );
        }
        let control = compile("");
        assert_ne!(body, control, "{field}");
        assert!(!export_form(&control).contains("<BorderColor>"));
    }
}

#[test]
fn measured_ten_field_properties_round_trip_and_refuse_invalid_shapes() {
    for (field, key, value, emitted_on_export) in MEASURED_TEN {
        let control = form(field, "");
        let control_body = compile_native_form_body_through(control.as_bytes(), None, None, None)
            .unwrap_or_else(|e| panic!("{field} control: {e:#}"));
        let scalar = format!("<{key}>{value}</{key}>");
        parse_form_xml_body_properties(form(field, &scalar).as_bytes()).unwrap();

        let body =
            compile_native_form_body_through(form(field, &scalar).as_bytes(), None, None, None)
                .unwrap_or_else(|e| panic!("{field}.{key}={value} should compile: {e:#}"));
        let exported = export_form(&body);
        if emitted_on_export {
            assert!(
                exported.contains(&scalar),
                "{field}.{key}={value} missing from exported XML:\n{exported}"
            );
            assert_ne!(
                body, control_body,
                "{field}.{key}={value} must differ from control"
            );
        } else {
            assert_eq!(
                body, control_body,
                "{field}.{key}={value} is the platform default and must match control"
            );
            assert!(
                !exported.contains(&format!("<{key}>")),
                "{field}.{key}={value} default must be omitted on export:\n{exported}"
            );
        }

        // Empty and invalid values must remain fail-closed without leaking content.
        for child in [
            format!("<{key}/>"),
            format!("<{key}></{key}>"),
            format!(
                r#"<f:{key} xmlns:f="http://v8.1c.ru/8.3/xcf/logform">private-content</f:{key}>"#
            ),
        ] {
            let xml = form(field, &child);
            let result = compile_native_form_body_through(xml.as_bytes(), None, None, None);
            let Err(error) = result else {
                panic!("{field}.{key} invalid child {child} was silently accepted")
            };
            let message = format!("{error:#}");
            assert!(
                message.contains(field) && message.contains(key),
                "{message}"
            );
            assert!(!message.contains("private-content"), "{message}");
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
    for (field, key, value, _) in MEASURED_TEN {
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
