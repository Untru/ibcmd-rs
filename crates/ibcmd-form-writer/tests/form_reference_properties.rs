use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_form_body::layout_8_5_1::{Node, down_convert_form_body_8_5_1, parse_raw_node};
use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::compile_native_form_body_through;

const ZERO_BORDER: &str = r#"<Border ref="0"/>"#;
const STYLE_BORDER: &str = r#"<Border ref="style:ControlBorder"/>"#;
const MODE: &str = "<SpecialTextInputMode>DigitsAndPunctuation</SpecialTextInputMode>";

fn compile(version: &str, kind: &str, property: &str) -> anyhow::Result<String> {
    let xml = format!(
        r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}"
    xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui">
    <AutoCommandBar name="FormCommandBar" id="-1"/>
    <ChildItems>
        <{kind} name="Probe" id="1">
            {property}
            <ContextMenu name="Menu" id="2"/>
            <ExtendedTooltip name="Tip" id="3"/>
        </{kind}>
        <PictureDecoration name="Next" id="4">
            <ContextMenu name="NextMenu" id="5"/>
            <ExtendedTooltip name="NextTip" id="6"/>
        </PictureDecoration>
    </ChildItems>
    <Attributes/>
</Form>"#
    );
    compile_native_form_body_through(xml.as_bytes(), None, None, None)
}

// Inspect the stored record before the reader and writer can agree on a
// wrong code. The probe has an unshifted field header on both platforms.
fn probe_fields(node: &Node) -> Option<&[Node]> {
    let Node::List(fields) = node else {
        return None;
    };
    if fields
        .iter()
        .any(|field| field.as_leaf() == Some(r#""Probe""#))
    {
        return Some(fields);
    }
    fields.iter().find_map(probe_fields)
}

fn check(kind: &str, property: &str) -> anyhow::Result<()> {
    for version in ["2.20", "2.21"] {
        let body = compile(version, kind, property)?;
        let mut parsed = parse_form_body_plain(&body)?;
        let layout = parse_raw_node(&parsed.layout)?;
        let fields = probe_fields(&layout).expect("probe record");
        let (bag, slot) = match kind {
            "PictureDecoration" => (18, 7),
            "LabelField" => (39, 14),
            "InputField" => (39, 60),
            _ => unreachable!(),
        };
        let Node::List(options) = &fields[bag] else {
            panic!("missing options")
        };
        let stored = options[slot].to_text();
        match property {
            ZERO_BORDER => assert_eq!(stored, "{3,1,{0},0,0,0}"),
            STYLE_BORDER => assert_eq!(stored, "{3,1,{-18},1,1,0}"),
            MODE => assert_eq!(stored, "2"),
            "" => assert_ne!(stored, "{3,1,{0},0,0,0}"),
            _ => unreachable!(),
        }
        if version == "2.21" {
            parsed = down_convert_form_body_8_5_1(&parsed)?.0;
        }
        let xml = extract_form_body_xml_from_body_timed(
            &parsed,
            &FormParseContext::new(
                &Default::default(),
                &Default::default(),
                &Default::default(),
                &Default::default(),
                &Default::default(),
                &Default::default(),
                &Default::default(),
                None,
                None,
            ),
            None,
        )
        .expect("read the compiled form");
        let mut rest = xml.as_str();
        for expected in [
            &format!(r#"<{kind} name="Probe" id="1">"#),
            property,
            r#"<ContextMenu name="Menu" id="2"/>"#,
            r#"<ExtendedTooltip name="Tip" id="3"/>"#,
            &format!("</{kind}>"),
            r#"<PictureDecoration name="Next" id="4">"#,
        ]
        .into_iter()
        .filter(|value| !value.is_empty())
        {
            rest = rest
                .split_once(expected)
                .unwrap_or_else(|| panic!("{version}: missing {expected} in {xml}"))
                .1;
        }
        assert_eq!(
            xml.matches("<Border").count(),
            usize::from(matches!(property, ZERO_BORDER | STYLE_BORDER))
        );
        assert_eq!(
            xml.matches("<SpecialTextInputMode>").count(),
            usize::from(property == MODE)
        );
    }
    Ok(())
}

#[test]
fn absent_picture_border_stays_absent() -> anyhow::Result<()> {
    check("PictureDecoration", "")
}

#[test]
fn picture_decoration_preserves_zero_border_reference() -> anyhow::Result<()> {
    check("PictureDecoration", ZERO_BORDER)
}

#[test]
fn label_field_preserves_zero_border_reference() -> anyhow::Result<()> {
    check("LabelField", ZERO_BORDER)?;
    check("LabelField", STYLE_BORDER)
}

#[test]
fn input_field_preserves_digits_and_punctuation() -> anyhow::Result<()> {
    check("InputField", MODE)
}

#[test]
fn unknown_or_mixed_properties_still_refuse_the_form() {
    for version in ["2.20", "2.21"] {
        for property in [
            r#"<Border ref="1"/>"#,
            r#"<Border ref="0" width="1"/>"#,
            r#"<Border ref="0" gap="false"/>"#,
            r#"<Border ref="0"/><Border ref="0"/>"#,
            r#"<Border ref="0"><v8ui:style xsi:type="v8ui:ControlBorderType">Single</v8ui:style></Border>"#,
        ] {
            assert!(
                compile(version, "LabelField", property).is_err(),
                "{version}: {property}"
            );
        }
        let unknown = "<SpecialTextInputMode>Unknown</SpecialTextInputMode>";
        assert!(compile(version, "InputField", unknown).is_err());
    }
}
