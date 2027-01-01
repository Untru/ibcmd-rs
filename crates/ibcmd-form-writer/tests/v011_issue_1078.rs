//! Clean-room regression suite for GitHub issue #1078:
//! exact native write/read parity for all ten form element properties plus
//! `PeriodField` `DataPath` across both 8.3.27.2214 (XML 2.20) and 8.5.1.1150
//! (XML 2.21) storage layouts.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow};
use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_form_body::layout_8_5_1::{Node, down_convert_form_body_8_5_1, parse_node};
use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::compile_native_form_body_through;
use ibcmd_form_writer::form::xml_2_21_writer::apply_form_facts_8_5_1;

const EDITIONS: [&str; 2] = ["2.20", "2.21"];

fn make_form(version: &str, field: &str, properties: &str, attributes: &str) -> String {
    let attrs_block = if attributes.is_empty() {
        "<Attributes/>".to_string()
    } else {
        format!("<Attributes>\n{attributes}\n\t</Attributes>")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="{version}">
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<{field} name="Probe" id="1">
			{properties}
			<ContextMenu name="Menu" id="2"/>
			<ExtendedTooltip name="Tip" id="3"/>
		</{field}>
	</ChildItems>
	{attrs_block}
</Form>"#
    )
}

fn export_form(compiled: &str, version: &str) -> Result<String> {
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
    let parsed = parse_form_body_plain(compiled)?;
    if version == "2.21" {
        let (converted_body, facts) = down_convert_form_body_8_5_1(&parsed)?;
        let base_xml = extract_form_body_xml_from_body_timed(&converted_body, &ctx, None)
            .ok_or_else(|| anyhow!("expected 2.21 compiled body to export"))?;
        let (xml, _) = apply_form_facts_8_5_1(base_xml, &facts, &object_refs, None, false)?;
        Ok(xml.replacen("version=\"2.20\"", "version=\"2.21\"", 1))
    } else {
        extract_form_body_xml_from_body_timed(&parsed, &ctx, None)
            .ok_or_else(|| anyhow!("expected 2.20 compiled body to export"))
    }
}

fn find_probe_record(node: &Node) -> Option<&[Node]> {
    let Node::List(members) = node else {
        return None;
    };
    if members.get(6).and_then(Node::as_leaf) == Some("\"Probe\"") {
        return Some(members);
    }
    members.iter().find_map(find_probe_record)
}

fn probe_options_slot(compiled: &str, slot: usize) -> Result<String> {
    let parsed = parse_form_body_plain(compiled)?;
    let root = parse_node(&parsed.layout)?;
    let record = find_probe_record(&root).ok_or_else(|| anyhow!("Probe record not found"))?;
    let Node::List(options) = record.get(39).ok_or_else(|| anyhow!("options missing"))? else {
        return Err(anyhow!("options slot is not a list"));
    };
    let member = options
        .get(slot)
        .ok_or_else(|| anyhow!("option slot {slot} out of bounds"))?;
    Ok(member.to_text())
}

fn probe_record_slot(compiled: &str, slot: usize) -> Result<String> {
    let parsed = parse_form_body_plain(compiled)?;
    let root = parse_node(&parsed.layout)?;
    let record = find_probe_record(&root).ok_or_else(|| anyhow!("Probe record not found"))?;
    let member = record
        .get(slot)
        .ok_or_else(|| anyhow!("record slot {slot} out of bounds"))?;
    Ok(member.to_text())
}

#[test]
fn label_password_mode_round_trips_in_all_dialects() -> Result<()> {
    use ibcmd_form_schema::FormLabelFieldOptionSlot;
    for version in ["2.20", "2.21", "2.22"] {
        for (property, code) in [
            ("", "2"),
            ("<PasswordMode>false</PasswordMode>", "0"),
            ("<PasswordMode>true</PasswordMode>", "1"),
        ] {
            let xml = make_form(version, "LabelField", property, "");
            let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
            let slot = FormLabelFieldOptionSlot::PasswordMode.index();
            assert_eq!(probe_options_slot(&body, slot)?, code, "{version}");
            let modern =
                ibcmd_form_body::layout_8_5_1::is_form_body_8_5_1(&parse_form_body_plain(&body)?);
            let exported = export_form(&body, if modern { "2.21" } else { "2.20" })?;
            assert_eq!(
                exported.matches("<PasswordMode>").count(),
                usize::from(!property.is_empty())
            );
            assert!(exported.contains(property));
        }
    }
    Ok(())
}

#[test]
fn ten_field_properties_exact_slots_and_round_trip_in_both_editions() -> Result<()> {
    // (field, property, non_default_value, default_value, option_slot, non_default_code, default_code)
    let scalar_cases: [(&str, &str, &str, &str, usize, &str, &str); 11] = [
        (
            "CalendarField",
            "CalendarNavigation",
            "false",
            "true",
            7,
            "0",
            "1",
        ),
        (
            "CalendarField",
            "EnableStartDrag",
            "true",
            "false",
            12,
            "1",
            "0",
        ),
        (
            "FormattedDocumentField",
            "Output",
            "Enable",
            "Auto",
            5,
            "1",
            "0",
        ),
        (
            "FormattedDocumentField",
            "Output",
            "Disable",
            "Auto",
            5,
            "2",
            "0",
        ),
        ("TextDocumentField", "Output", "Enable", "Auto", 5, "1", "0"),
        (
            "TextDocumentField",
            "Output",
            "Disable",
            "Auto",
            5,
            "2",
            "0",
        ),
        (
            "ProgressBarField",
            "Orientation",
            "Vertical",
            "Horizontal",
            7,
            "1",
            "0",
        ),
        (
            "ProgressBarField",
            "VerticalStretch",
            "true",
            "false",
            4,
            "1",
            "0",
        ),
        (
            "TrackBarField",
            "AutoMaxHeight",
            "false",
            "true",
            16,
            "0",
            "1",
        ),
        (
            "TrackBarField",
            "Orientation",
            "Vertical",
            "Horizontal",
            8,
            "1",
            "0",
        ),
        (
            "TrackBarField",
            "VerticalStretch",
            "true",
            "false",
            4,
            "1",
            "0",
        ),
    ];

    for version in EDITIONS {
        for (field, prop, non_default, default_val, slot, non_default_code, default_code) in
            scalar_cases
        {
            let ctrl_xml = make_form(version, field, "", "");
            let ctrl_body =
                compile_native_form_body_through(ctrl_xml.as_bytes(), None, None, None)?;
            assert_eq!(
                probe_options_slot(&ctrl_body, slot)?,
                default_code,
                "{version} {field}.{prop} control slot {slot}"
            );

            // Explicit default value canonicalizes identically to control.
            let def_tag = format!("<{prop}>{default_val}</{prop}>");
            let def_xml = make_form(version, field, &def_tag, "");
            let def_body = compile_native_form_body_through(def_xml.as_bytes(), None, None, None)?;
            assert_eq!(
                def_body, ctrl_body,
                "{version} {field}.{prop}={default_val} must match control bytes"
            );
            let def_exported = export_form(&def_body, version)?;
            assert!(
                !def_exported.contains(&format!("<{prop}>")),
                "{version} {field}.{prop}={default_val} default must be omitted on export:\n{def_exported}"
            );

            // Non-default value writes the exact measured slot and round-trips cleanly.
            let val_tag = format!("<{prop}>{non_default}</{prop}>");
            let val_xml = make_form(version, field, &val_tag, "");
            let val_body = compile_native_form_body_through(val_xml.as_bytes(), None, None, None)?;
            assert_eq!(
                probe_options_slot(&val_body, slot)?,
                non_default_code,
                "{version} {field}.{prop}={non_default} slot {slot}"
            );
            let val_exported = export_form(&val_body, version)?;
            assert!(
                val_exported.contains(&val_tag),
                "{version} {field}.{prop}={non_default} missing in export:\n{val_exported}"
            );

            // Second compile of the exported XML is byte-identical.
            let recompiled =
                compile_native_form_body_through(val_exported.as_bytes(), None, None, None)?;
            assert_eq!(
                recompiled, val_body,
                "{version} {field}.{prop}={non_default} second round-trip body mismatch"
            );
        }
    }
    Ok(())
}

#[test]
fn input_field_allow_multiple_values_duplicates_matches_native_in_both_editions() -> Result<()> {
    for version in EDITIONS {
        let ctrl_xml = make_form(version, "InputField", "", "");
        let ctrl_body = compile_native_form_body_through(ctrl_xml.as_bytes(), None, None, None)?;
        assert_eq!(probe_options_slot(&ctrl_body, 62)?, "{0}");

        // Explicit default `false` stays `{0}` and is omitted on export.
        let false_xml = make_form(
            version,
            "InputField",
            "<AllowMultipleValuesDuplicates>false</AllowMultipleValuesDuplicates>",
            "",
        );
        let false_body = compile_native_form_body_through(false_xml.as_bytes(), None, None, None)?;
        assert_eq!(
            false_body, ctrl_body,
            "{version} default false matches control"
        );
        let false_exported = export_form(&false_body, version)?;
        assert!(!false_exported.contains("<AllowMultipleValuesDuplicates>"));

        // Non-default `true` expands options[62] to a 20-member bag with member 3 == 1.
        let true_xml = make_form(
            version,
            "InputField",
            "<AllowMultipleValuesDuplicates>true</AllowMultipleValuesDuplicates>",
            "",
        );
        let true_body = compile_native_form_body_through(true_xml.as_bytes(), None, None, None)?;
        let bag_text = probe_options_slot(&true_body, 62)?;
        let bag_node = parse_node(&bag_text)?;
        let Node::List(members) = bag_node else {
            panic!("expected 20-member bag at options[62]");
        };
        assert_eq!(members.len(), 20, "{version} bag len: {bag_text}");
        assert_eq!(members[0].as_leaf(), Some("1"));
        assert_eq!(members[2].as_leaf(), Some("0"));
        assert_eq!(members[3].as_leaf(), Some("1"));

        let true_exported = export_form(&true_body, version)?;
        assert!(
            true_exported
                .contains("<AllowMultipleValuesDuplicates>true</AllowMultipleValuesDuplicates>"),
            "{version} exported XML missing AllowMultipleValuesDuplicates:\n{true_exported}"
        );
        let recompiled =
            compile_native_form_body_through(true_exported.as_bytes(), None, None, None)?;
        assert_eq!(
            recompiled, true_body,
            "{version} second round-trip body mismatch"
        );

        // Combined with sibling multiple-values properties: false keeps member 3 == 0.
        let combo_false_xml = make_form(
            version,
            "InputField",
            "<AllowInputEmptyMultipleValues>true</AllowInputEmptyMultipleValues><AllowMultipleValuesDuplicates>false</AllowMultipleValuesDuplicates><ExtendedEditMultipleValues>true</ExtendedEditMultipleValues>",
            "",
        );
        let combo_false_body =
            compile_native_form_body_through(combo_false_xml.as_bytes(), None, None, None)?;
        let bag_node = parse_node(&probe_options_slot(&combo_false_body, 62)?)?;
        let Node::List(members) = bag_node else {
            panic!("expected 20-member bag");
        };
        assert_eq!(members[2].as_leaf(), Some("1"));
        assert_eq!(members[3].as_leaf(), Some("0"));
        let combo_false_exported = export_form(&combo_false_body, version)?;
        assert!(
            combo_false_exported
                .contains("<AllowInputEmptyMultipleValues>true</AllowInputEmptyMultipleValues>")
        );
        assert!(!combo_false_exported.contains("<AllowMultipleValuesDuplicates>"));
        assert!(
            combo_false_exported
                .contains("<ExtendedEditMultipleValues>true</ExtendedEditMultipleValues>")
        );

        // Combined with both true: verifies native order AllowInputEmpty < AllowDuplicates < ExtendedEdit.
        let combo_true_xml = make_form(
            version,
            "InputField",
            "<AllowInputEmptyMultipleValues>true</AllowInputEmptyMultipleValues><AllowMultipleValuesDuplicates>true</AllowMultipleValuesDuplicates><ExtendedEditMultipleValues>true</ExtendedEditMultipleValues>",
            "",
        );
        let combo_true_body =
            compile_native_form_body_through(combo_true_xml.as_bytes(), None, None, None)?;
        let combo_true_exported = export_form(&combo_true_body, version)?;
        let pos_empty = combo_true_exported
            .find("<AllowInputEmptyMultipleValues>true</AllowInputEmptyMultipleValues>")
            .expect("AllowInputEmptyMultipleValues");
        let pos_dup = combo_true_exported
            .find("<AllowMultipleValuesDuplicates>true</AllowMultipleValuesDuplicates>")
            .expect("AllowMultipleValuesDuplicates");
        let pos_ext = combo_true_exported
            .find("<ExtendedEditMultipleValues>true</ExtendedEditMultipleValues>")
            .expect("ExtendedEditMultipleValues");
        assert!(
            pos_empty < pos_dup && pos_dup < pos_ext,
            "{version} InputField tail order mismatch:\n{combo_true_exported}"
        );
    }
    Ok(())
}

#[test]
fn period_field_data_path_round_trips_in_both_editions_and_refuses_invalid() -> Result<()> {
    let period_attr = r#"		<Attribute name="PeriodVal" id="1">
			<Type>
				<v8:Type>v8:StandardPeriod</v8:Type>
			</Type>
		</Attribute>"#;

    for version in EDITIONS {
        // Control without DataPath keeps slot 11 == {0}.
        let ctrl_xml = make_form(version, "PeriodField", "", period_attr);
        let ctrl_body = compile_native_form_body_through(ctrl_xml.as_bytes(), None, None, None)?;
        assert_eq!(probe_record_slot(&ctrl_body, 11)?, "{0}");

        // Bound PeriodField writes slot 11 == {1,{1}} and round-trips <DataPath>PeriodVal</DataPath>.
        let bound_xml = make_form(
            version,
            "PeriodField",
            "<DataPath>PeriodVal</DataPath><Width>20</Width><AutoMaxHeight>false</AutoMaxHeight>",
            period_attr,
        );
        let bound_body = compile_native_form_body_through(bound_xml.as_bytes(), None, None, None)?;
        assert_eq!(
            probe_record_slot(&bound_body, 11)?,
            "{1,{1}}",
            "{version} PeriodField slot 11 DataPath encoding"
        );
        let exported = export_form(&bound_body, version)?;
        let pos_dp = exported
            .find("<DataPath>PeriodVal</DataPath>")
            .expect("PeriodField DataPath missing in export");
        let pos_width = exported
            .find("<Width>20</Width>")
            .expect("PeriodField Width missing in export");
        let pos_amh = exported
            .find("<AutoMaxHeight>false</AutoMaxHeight>")
            .expect("PeriodField AutoMaxHeight missing in export");
        assert!(
            pos_dp < pos_width && pos_width < pos_amh,
            "{version} PeriodField order mismatch:\n{exported}"
        );
        let recompiled = compile_native_form_body_through(exported.as_bytes(), None, None, None)?;
        assert_eq!(
            recompiled, bound_body,
            "{version} PeriodField second round-trip"
        );

        // Unbound DataPath (no matching attribute) must fail closed.
        let unbound_xml = make_form(version, "PeriodField", "<DataPath>PeriodVal</DataPath>", "");
        assert!(
            compile_native_form_body_through(unbound_xml.as_bytes(), None, None, None).is_err(),
            "{version} PeriodField unbound DataPath must refuse"
        );

        // Malformed/empty DataPath shapes must fail closed.
        for bad in [
            "<DataPath/>",
            "<DataPath></DataPath>",
            "<DataPath> </DataPath>",
            "<DataPath>A..B</DataPath>",
            "<DataPath>A B</DataPath>",
        ] {
            let bad_xml = make_form(version, "PeriodField", bad, period_attr);
            assert!(
                compile_native_form_body_through(bad_xml.as_bytes(), None, None, None).is_err(),
                "{version} PeriodField malformed {bad} must refuse"
            );
        }
    }
    Ok(())
}

#[test]
fn combined_property_export_order_matches_native_1c() -> Result<()> {
    for version in EDITIONS {
        // CalendarField: SelectionMode < ShowCurrentDate < CalendarNavigation < EnableStartDrag < EnableDrag < ShowMonthsPanel
        let cal_xml = make_form(
            version,
            "CalendarField",
            "<SelectionMode>Multiple</SelectionMode><ShowCurrentDate>false</ShowCurrentDate><CalendarNavigation>false</CalendarNavigation><EnableStartDrag>true</EnableStartDrag><EnableDrag>true</EnableDrag><ShowMonthsPanel>true</ShowMonthsPanel>",
            "",
        );
        let cal_exp = export_form(
            &compile_native_form_body_through(cal_xml.as_bytes(), None, None, None)?,
            version,
        )?;
        let cal_positions = [
            "<SelectionMode>Multiple</SelectionMode>",
            "<ShowCurrentDate>false</ShowCurrentDate>",
            "<CalendarNavigation>false</CalendarNavigation>",
            "<EnableStartDrag>true</EnableStartDrag>",
            "<EnableDrag>true</EnableDrag>",
            "<ShowMonthsPanel>true</ShowMonthsPanel>",
        ]
        .map(|needle| {
            cal_exp
                .find(needle)
                .unwrap_or_else(|| panic!("{version} missing {needle}:\n{cal_exp}"))
        });
        assert!(
            cal_positions.windows(2).all(|w| w[0] < w[1]),
            "{version} CalendarField order:\n{cal_exp}"
        );

        // ProgressBarField: AutoMaxHeight < VerticalStretch < MaxValue < Orientation < Representation < ShowPercent
        let prg_xml = make_form(
            version,
            "ProgressBarField",
            "<AutoMaxHeight>false</AutoMaxHeight><VerticalStretch>true</VerticalStretch><MaxValue>50</MaxValue><Orientation>Vertical</Orientation><Representation>Broken</Representation><ShowPercent>true</ShowPercent>",
            "",
        );
        let prg_exp = export_form(
            &compile_native_form_body_through(prg_xml.as_bytes(), None, None, None)?,
            version,
        )?;
        let prg_positions = [
            "<AutoMaxHeight>false</AutoMaxHeight>",
            "<VerticalStretch>true</VerticalStretch>",
            "<MaxValue>50</MaxValue>",
            "<Orientation>Vertical</Orientation>",
            "<Representation>Broken</Representation>",
            "<ShowPercent>true</ShowPercent>",
        ]
        .map(|needle| {
            prg_exp
                .find(needle)
                .unwrap_or_else(|| panic!("{version} missing {needle}:\n{prg_exp}"))
        });
        assert!(
            prg_positions.windows(2).all(|w| w[0] < w[1]),
            "{version} ProgressBarField order:\n{prg_exp}"
        );

        // TrackBarField: AutoMaxHeight < VerticalStretch < MinValue < MaxValue < Step < LargeStep < MarkingStep < Orientation < MarkingAppearance
        let trk_xml = make_form(
            version,
            "TrackBarField",
            "<AutoMaxHeight>false</AutoMaxHeight><VerticalStretch>true</VerticalStretch><MinValue>5</MinValue><MaxValue>50</MaxValue><Step>2</Step><LargeStep>20</LargeStep><MarkingStep>10</MarkingStep><Orientation>Vertical</Orientation><MarkingAppearance>BothSides</MarkingAppearance>",
            "",
        );
        let trk_exp = export_form(
            &compile_native_form_body_through(trk_xml.as_bytes(), None, None, None)?,
            version,
        )?;
        let trk_positions = [
            "<AutoMaxHeight>false</AutoMaxHeight>",
            "<VerticalStretch>true</VerticalStretch>",
            "<MinValue>5</MinValue>",
            "<MaxValue>50</MaxValue>",
            "<Step>2</Step>",
            "<LargeStep>20</LargeStep>",
            "<MarkingStep>10</MarkingStep>",
            "<Orientation>Vertical</Orientation>",
            "<MarkingAppearance>BothSides</MarkingAppearance>",
        ]
        .map(|needle| {
            trk_exp
                .find(needle)
                .unwrap_or_else(|| panic!("{version} missing {needle}:\n{trk_exp}"))
        });
        assert!(
            trk_positions.windows(2).all(|w| w[0] < w[1]),
            "{version} TrackBarField order:\n{trk_exp}"
        );

        // FormattedDocumentField: VerticalStretch < Output < BorderColor
        let fmt_xml = make_form(
            version,
            "FormattedDocumentField",
            "<VerticalStretch>false</VerticalStretch><Output>Disable</Output><BorderColor>style:BorderColor</BorderColor>",
            "",
        );
        let fmt_exp = export_form(
            &compile_native_form_body_through(fmt_xml.as_bytes(), None, None, None)?,
            version,
        )?;
        let fmt_positions = [
            "<VerticalStretch>false</VerticalStretch>",
            "<Output>Disable</Output>",
            "<BorderColor>style:BorderColor</BorderColor>",
        ]
        .map(|needle| {
            fmt_exp
                .find(needle)
                .unwrap_or_else(|| panic!("{version} missing {needle}:\n{fmt_exp}"))
        });
        assert!(
            fmt_positions.windows(2).all(|w| w[0] < w[1]),
            "{version} FormattedDocumentField order:\n{fmt_exp}"
        );
    }
    Ok(())
}

#[test]
fn text_document_output_follows_stretch_and_precedes_back_color() -> Result<()> {
    let properties = [
        "<Height>8</Height>",
        "<VerticalStretch>false</VerticalStretch>",
        "<Output>Disable</Output>",
        "<BackColor>style:FieldBackColor</BackColor>",
    ];
    for version in EDITIONS {
        let xml = make_form(version, "TextDocumentField", &properties.concat(), "").replace(
            "<Form ",
            r#"<Form xmlns:style="http://v8.1c.ru/8.1/data/ui/style" "#,
        );
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        let exported = export_form(&body, version)?;
        assert!(!exported.contains("<BorderColor>"), "{version}: {exported}");
        let positions = properties.map(|property| {
            exported
                .find(property)
                .unwrap_or_else(|| panic!("{version} missing {property}: {exported}"))
        });
        assert!(
            positions.windows(2).all(|w| w[0] < w[1]),
            "{version}: {exported}"
        );
    }
    Ok(())
}

#[test]
fn invalid_values_on_all_ten_properties_remain_fail_closed() {
    let invalid_cases = [
        ("CalendarField", "CalendarNavigation", "yes"),
        ("CalendarField", "EnableStartDrag", "1"),
        ("FormattedDocumentField", "Output", "Use"),
        ("TextDocumentField", "Output", "Use"),
        ("InputField", "AllowMultipleValuesDuplicates", "yes"),
        ("ProgressBarField", "Orientation", "Diagonal"),
        ("ProgressBarField", "VerticalStretch", "yes"),
        ("TrackBarField", "AutoMaxHeight", "0"),
        ("TrackBarField", "Orientation", "Diagonal"),
        ("TrackBarField", "VerticalStretch", "1"),
    ];

    for version in EDITIONS {
        for (field, prop, bad_value) in invalid_cases {
            for fragment in [
                format!("<{prop}>{bad_value}</{prop}>"),
                format!("<{prop}/>"),
                format!("<{prop}></{prop}>"),
                format!("<{prop}>secret-sentinel</{prop}>"),
            ] {
                let xml = make_form(version, field, &fragment, "");
                let Err(error) = compile_native_form_body_through(xml.as_bytes(), None, None, None)
                else {
                    panic!("{version} {field}.{prop} ({fragment}) should have refused");
                };
                let msg = format!("{error:#}");
                assert!(
                    msg.contains(field) && msg.contains(prop),
                    "{version} {field}.{prop} error should name owner & property: {msg}"
                );
                assert!(
                    !msg.contains("secret-sentinel"),
                    "{version} {field}.{prop} leaked private value: {msg}"
                );
            }
        }
    }
}
