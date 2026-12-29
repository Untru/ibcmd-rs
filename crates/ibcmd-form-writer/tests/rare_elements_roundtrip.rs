use std::collections::{BTreeMap, BTreeSet};

use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_writer::compile_native_form_body_through;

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

fn roundtrip(child_items: &str, attributes: &str) -> String {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		{child_items}
	</ChildItems>
	<Attributes>{attributes}</Attributes>
</Form>"#
    );
    let compiled = compile_native_form_body_through(xml.as_bytes(), None, None, None)
        .unwrap_or_else(|e| panic!("compile failed: {e:#}\nXML:\n{xml}"));
    export_form(&compiled)
}

#[test]
fn dendrogram_field_roundtrips_geometry_and_title() {
    let exported = roundtrip(
        r#"<DendrogramField name="Dendro" id="1">
			<Width>51</Width>
			<Height>11</Height>
			<AutoMaxWidth>false</AutoMaxWidth>
			<MaxWidth>12</MaxWidth>
			<AutoMaxHeight>false</AutoMaxHeight>
			<MaxHeight>8</MaxHeight>
			<HorizontalStretch>false</HorizontalStretch>
			<VerticalStretch>false</VerticalStretch>
			<TitleLocation>Top</TitleLocation>
			<ContextMenu name="DendroMenu" id="2"/>
			<ExtendedTooltip name="DendroTip" id="3"/>
		</DendrogramField>"#,
        "",
    );
    for needle in [
        r#"<DendrogramField name="Dendro" id="1">"#,
        "<Width>51</Width>",
        "<Height>11</Height>",
        "<AutoMaxWidth>false</AutoMaxWidth>",
        "<MaxWidth>12</MaxWidth>",
        "<AutoMaxHeight>false</AutoMaxHeight>",
        "<MaxHeight>8</MaxHeight>",
        "<HorizontalStretch>false</HorizontalStretch>",
        "<VerticalStretch>false</VerticalStretch>",
        "<TitleLocation>Top</TitleLocation>",
    ] {
        assert!(
            exported.contains(needle),
            "missing {needle} in:\n{exported}"
        );
    }
}

#[test]
fn standalone_auto_command_bar_roundtrips_enabled_align_and_autofill() {
    let exported = roundtrip(
        r#"<AutoCommandBar name="StandaloneBar" id="1">
			<Enabled>false</Enabled>
			<GroupVerticalAlign>Center</GroupVerticalAlign>
			<Autofill>false</Autofill>
		</AutoCommandBar>"#,
        "",
    );
    for needle in [
        r#"<AutoCommandBar name="StandaloneBar" id="1">"#,
        "<Enabled>false</Enabled>",
        "<GroupVerticalAlign>Center</GroupVerticalAlign>",
        "<Autofill>false</Autofill>",
    ] {
        assert!(
            exported.contains(needle),
            "missing {needle} in:\n{exported}"
        );
    }
}

#[test]
fn geographical_and_graphical_schema_fields_roundtrip_full_options() {
    let geo = roundtrip(
        r#"<GeographicalSchemaField name="Geo" id="1">
			<Width>52</Width>
			<Height>11</Height>
			<AutoMaxWidth>false</AutoMaxWidth>
			<MaxWidth>60</MaxWidth>
			<AutoMaxHeight>false</AutoMaxHeight>
			<MaxHeight>20</MaxHeight>
			<HorizontalStretch>false</HorizontalStretch>
			<VerticalStretch>false</VerticalStretch>
			<FixingInTable>Right</FixingInTable>
			<Output>Enable</Output>
			<BorderColor>win:ButtonFace</BorderColor>
			<ContextMenu name="GeoMenu" id="2"/>
			<ExtendedTooltip name="GeoTip" id="3"/>
		</GeographicalSchemaField>"#,
        "",
    );
    for needle in [
        r#"<GeographicalSchemaField name="Geo" id="1">"#,
        "<Width>52</Width>",
        "<Height>11</Height>",
        "<AutoMaxWidth>false</AutoMaxWidth>",
        "<MaxWidth>60</MaxWidth>",
        "<AutoMaxHeight>false</AutoMaxHeight>",
        "<MaxHeight>20</MaxHeight>",
        "<HorizontalStretch>false</HorizontalStretch>",
        "<VerticalStretch>false</VerticalStretch>",
        "<FixingInTable>Right</FixingInTable>",
        "<Output>Enable</Output>",
        "<BorderColor>win:ButtonFace</BorderColor>",
    ] {
        assert!(geo.contains(needle), "missing {needle} in:\n{geo}");
    }

    let graph = roundtrip(
        r#"<GraphicalSchemaField name="Graph" id="1">
			<MaxWidth>40</MaxWidth>
			<AutoMaxHeight>false</AutoMaxHeight>
			<MaxHeight>15</MaxHeight>
			<HorizontalStretch>false</HorizontalStretch>
			<VerticalStretch>false</VerticalStretch>
			<Output>Disable</Output>
			<BorderColor>web:AliceBlue</BorderColor>
			<ContextMenu name="GraphMenu" id="2"/>
			<ExtendedTooltip name="GraphTip" id="3"/>
		</GraphicalSchemaField>"#,
        "",
    );
    for needle in [
        "<MaxWidth>40</MaxWidth>",
        "<AutoMaxHeight>false</AutoMaxHeight>",
        "<MaxHeight>15</MaxHeight>",
        "<HorizontalStretch>false</HorizontalStretch>",
        "<VerticalStretch>false</VerticalStretch>",
        "<Output>Disable</Output>",
        "<BorderColor>web:AliceBlue</BorderColor>",
    ] {
        assert!(graph.contains(needle), "missing {needle} in:\n{graph}");
    }
}

#[test]
fn gantt_chart_and_pdf_document_fields_roundtrip_all_measured_options() {
    let gantt = roundtrip(
        r#"<GanttChartField name="Gantt" id="1">
			<EditMode>Directly</EditMode>
			<AutoMaxWidth>false</AutoMaxWidth>
			<MaxWidth>70</MaxWidth>
			<AutoMaxHeight>false</AutoMaxHeight>
			<MaxHeight>25</MaxHeight>
			<HorizontalStretch>false</HorizontalStretch>
			<VerticalStretch>false</VerticalStretch>
			<TableLocation>Left</TableLocation>
			<ValuesSelectionMode>Single</ValuesSelectionMode>
			<IntervalsSelectionMode>Multiple</IntervalsSelectionMode>
			<ShowHorizontalLinesFlag>false</ShowHorizontalLinesFlag>
			<ShowVerticalLinesFlag>true</ShowVerticalLinesFlag>
			<ContextMenu name="GanttMenu" id="2"/>
			<ExtendedTooltip name="GanttTip" id="3"/>
		</GanttChartField>"#,
        "",
    );
    for needle in [
        "<EditMode>Directly</EditMode>",
        "<AutoMaxWidth>false</AutoMaxWidth>",
        "<MaxWidth>70</MaxWidth>",
        "<AutoMaxHeight>false</AutoMaxHeight>",
        "<MaxHeight>25</MaxHeight>",
        "<HorizontalStretch>false</HorizontalStretch>",
        "<VerticalStretch>false</VerticalStretch>",
        "<TableLocation>Left</TableLocation>",
        "<ValuesSelectionMode>Single</ValuesSelectionMode>",
        "<IntervalsSelectionMode>Multiple</IntervalsSelectionMode>",
        "<ShowHorizontalLinesFlag>false</ShowHorizontalLinesFlag>",
        "<ShowVerticalLinesFlag>true</ShowVerticalLinesFlag>",
    ] {
        assert!(gantt.contains(needle), "missing {needle} in:\n{gantt}");
    }

    let pdf = roundtrip(
        r#"<PDFDocumentField name="Pdf" id="1">
			<AutoMaxWidth>false</AutoMaxWidth>
			<MaxWidth>80</MaxWidth>
			<AutoMaxHeight>false</AutoMaxHeight>
			<MaxHeight>30</MaxHeight>
			<HorizontalStretch>false</HorizontalStretch>
			<VerticalStretch>false</VerticalStretch>
			<Output>Enable</Output>
			<ViewStatusLocation>Bottom</ViewStatusLocation>
			<BorderColor>win:ButtonFace</BorderColor>
			<ContextMenu name="PdfMenu" id="2"/>
			<ExtendedTooltip name="PdfTip" id="3"/>
			<ViewStatusAddition name="PdfStatus" id="4">
				<AdditionSource>
					<Item>Pdf</Item>
					<Type>ViewStatusRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="PdfStatusMenu" id="5"/>
				<ExtendedTooltip name="PdfStatusTip" id="6"/>
			</ViewStatusAddition>
		</PDFDocumentField>"#,
        "",
    );
    for needle in [
        "<AutoMaxWidth>false</AutoMaxWidth>",
        "<MaxWidth>80</MaxWidth>",
        "<AutoMaxHeight>false</AutoMaxHeight>",
        "<MaxHeight>30</MaxHeight>",
        "<HorizontalStretch>false</HorizontalStretch>",
        "<VerticalStretch>false</VerticalStretch>",
        "<Output>Enable</Output>",
        "<BorderColor>win:ButtonFace</BorderColor>",
    ] {
        assert!(pdf.contains(needle), "missing {needle} in:\n{pdf}");
    }
    assert!(
        !pdf.contains("<ViewStatusLocation>"),
        "native 1C omits PDFDocumentField ViewStatusLocation on export:\n{pdf}"
    );
}

#[test]
fn progress_bar_pages_and_period_field_roundtrip_all_measured_options() {
    let progress = roundtrip(
        r#"<ProgressBarField name="Bar" id="1">
			<Height>2</Height>
			<AutoMaxHeight>false</AutoMaxHeight>
			<MaxHeight>4</MaxHeight>
			<MinWidth>5</MinWidth>
			<MinValue>1</MinValue>
			<MaxValue>102</MaxValue>
			<Representation>BrokenTilt</Representation>
			<ShowPercent>true</ShowPercent>
			<BorderColor>style:FormTextColor</BorderColor>
			<ContextMenu name="BarMenu" id="2"/>
			<ExtendedTooltip name="BarTip" id="3"/>
		</ProgressBarField>"#,
        "",
    );
    for needle in [
        "<Height>2</Height>",
        "<AutoMaxHeight>false</AutoMaxHeight>",
        "<MaxHeight>4</MaxHeight>",
        "<MinWidth>5</MinWidth>",
        "<MinValue>1</MinValue>",
        "<MaxValue>102</MaxValue>",
        "<Representation>BrokenTilt</Representation>",
        "<ShowPercent>true</ShowPercent>",
        "<BorderColor>style:FormTextColor</BorderColor>",
    ] {
        assert!(
            progress.contains(needle),
            "missing {needle} in:\n{progress}"
        );
    }

    let pages = roundtrip(
        r#"<Pages name="Tabs" id="1">
			<CurrentRowUse>Use</CurrentRowUse>
			<ExtendedTooltip name="TabsTip" id="2"/>
		</Pages>"#,
        "",
    );
    assert!(
        pages.contains("<CurrentRowUse>Use</CurrentRowUse>"),
        "missing CurrentRowUse=Use in:\n{pages}"
    );

    let period = roundtrip(
        r#"<PeriodField name="Per" id="1">
			<DataPath>PeriodVal</DataPath>
			<ReadOnly>true</ReadOnly>
			<TitleLocation>None</TitleLocation>
			<TitleHeight>1</TitleHeight>
			<HorizontalAlign>Center</HorizontalAlign>
			<VerticalAlign>Center</VerticalAlign>
			<TitleBackColor>#12AB34</TitleBackColor>
			<Font ref="sys:DefaultGUIFont" bold="true" kind="WindowsFont"/>
			<BorderColor>#12AB34</BorderColor>
			<ContextMenu name="PerMenu" id="2"/>
			<ExtendedTooltip name="PerTip" id="3"/>
		</PeriodField>"#,
        r#"<Attribute name="PeriodVal" id="1"><Type><v8:Type>v8:StandardPeriod</v8:Type></Type></Attribute>"#,
    );
    for needle in [
        "<DataPath>PeriodVal</DataPath>",
        "<ReadOnly>true</ReadOnly>",
        "<TitleLocation>None</TitleLocation>",
        "<TitleHeight>1</TitleHeight>",
        "<HorizontalAlign>Center</HorizontalAlign>",
        "<VerticalAlign>Center</VerticalAlign>",
        "<TitleBackColor>#12AB34</TitleBackColor>",
        r#"<Font ref="sys:DefaultGUIFont" bold="true" kind="WindowsFont"/>"#,
        "<BorderColor>#12AB34</BorderColor>",
    ] {
        assert!(period.contains(needle), "missing {needle} in:\n{period}");
    }
}
