//! Planner settings codec: EDT sparse sidecar `PlannerSettings.pnrs` ⟷ Designer dense
//! inline `<Settings xsi:type="pl:Planner">`.
//!
//! The committed cases use a clean-room minimized document that exercises every
//! witnessed shape (item, time-scale level, localized formats, colors, border, font).
//! `planner_witness_pairs_are_byte_exact` runs against the real installed-EDT/Designer
//! witness pairs when `IBCMD_EDT_PLANNER_LAB` points at a directory of
//! `<form>.edt.pnrs` + `<form>.designer.xml` pairs.

use formats_xml::emit::{Envelope, render};

const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";

/// Clean-room EDT sidecar in the witnessed sparse shape.
const EDT_SPARSE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<planner:PlannerSettings xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:core="http://g5.1c.ru/v8/dt/mcore" xmlns:planner="http://g5.1c.ru/v8/dt/planner/model">
  <items>
    <value xsi:type="core:UndefinedValue"/>
    <begin>2020-01-02T03:04:05</begin>
    <end>2020-01-02T06:07:08</end>
    <text>Item</text>
    <border xsi:type="core:BorderDef">
      <style>Single</style>
      <width>1</width>
    </border>
    <font xsi:type="core:AutoFont"/>
    <replacementDate>0001-01-01T00:00:00</replacementDate>
    <itemId>11111111-2222-4333-8444-555555555555</itemId>
  </items>
  <alignItemBoundariesByTimeScale>true</alignItemBoundariesByTimeScale>
  <showWrappedHeaders>true</showWrappedHeaders>
  <showWrappedTimeScaleHeaders>true</showWrappedTimeScaleHeaders>
  <showCurrentDate>true</showCurrentDate>
  <wrappedTimeScaleHeaderFormat>
    <key>#</key>
    <value>FMT1</value>
  </wrappedTimeScaleHeaderFormat>
  <wrappedTimeScaleHeaderFormat>
    <key>ru</key>
    <value>FMT2</value>
  </wrappedTimeScaleHeaderFormat>
  <periodicVariantRepetition>2</periodicVariantRepetition>
  <periodicVariantUnit>Week</periodicVariantUnit>
  <border xsi:type="core:BorderDef">
    <style>Single</style>
    <width>1</width>
  </border>
  <textColor xsi:type="core:ColorRef">
    <color>Style.FormTextColor</color>
  </textColor>
  <font xsi:type="core:AutoFont"/>
  <beginOfRepresentationPeriod>0001-01-01T00:00:00</beginOfRepresentationPeriod>
  <endOfRepresentationPeriod>0001-01-01T00:00:00</endOfRepresentationPeriod>
  <itemsTimeRepresentation>BeginTime</itemsTimeRepresentation>
  <timeScale>
    <levels>
      <measure>Day</measure>
      <interval>1</interval>
      <show>true</show>
      <line>
        <width>1</width>
        <style>Solid</style>
      </line>
      <dayFormatRule>MonthDayWeekDay</dayFormatRule>
      <format>
        <key>#</key>
        <value>DF=&quot;DD&quot;</value>
      </format>
      <labels/>
      <showPereodicalLabels>true</showPereodicalLabels>
    </levels>
  </timeScale>
  <periods>
    <begin>2020-01-02T00:00:00</begin>
    <end>2020-01-02T23:59:59</end>
  </periods>
</planner:PlannerSettings>
"#;

/// Clean-room Designer dense block corresponding to [`EDT_SPARSE`].
const DESIGNER_DENSE: &str = r#"<Settings xmlns:pl="http://v8.1c.ru/8.3/data/planner" xsi:type="pl:Planner">
	<pl:item>
		<pl:value xsi:nil="true"/>
		<pl:text>Item</pl:text>
		<pl:tooltip/>
		<pl:begin>2020-01-02T03:04:05</pl:begin>
		<pl:end>2020-01-02T06:07:08</pl:end>
		<pl:borderColor>auto</pl:borderColor>
		<pl:backColor>auto</pl:backColor>
		<pl:textColor>auto</pl:textColor>
		<pl:font kind="AutoFont"/>
		<pl:dimensionValues/>
		<pl:replacementDate>0001-01-01T00:00:00</pl:replacementDate>
		<pl:deleted>false</pl:deleted>
		<pl:id>11111111-2222-4333-8444-555555555555</pl:id>
		<pl:textFormatted>false</pl:textFormatted>
		<pl:border width="1">
			<v8ui:style xsi:type="v8ui:ControlBorderType">Single</v8ui:style>
		</pl:border>
		<pl:editMode>EnableEdit</pl:editMode>
	</pl:item>
	<pl:borderColor>auto</pl:borderColor>
	<pl:backColor>auto</pl:backColor>
	<pl:textColor>style:FormTextColor</pl:textColor>
	<pl:lineColor>auto</pl:lineColor>
	<pl:font kind="AutoFont"/>
	<pl:beginOfRepresentationPeriod>0001-01-01T00:00:00</pl:beginOfRepresentationPeriod>
	<pl:endOfRepresentationPeriod>0001-01-01T00:00:00</pl:endOfRepresentationPeriod>
	<pl:alignElementsOfTimeScale>true</pl:alignElementsOfTimeScale>
	<pl:displayTimeScaleWrapHeaders>true</pl:displayTimeScaleWrapHeaders>
	<pl:displayWrapHeaders>true</pl:displayWrapHeaders>
	<pl:timeScaleWrapHeadersFormat>
		<v8:item>
			<v8:lang>#</v8:lang>
			<v8:content>FMT1</v8:content>
		</v8:item>
		<v8:item>
			<v8:lang>ru</v8:lang>
			<v8:content>FMT2</v8:content>
		</v8:item>
	</pl:timeScaleWrapHeadersFormat>
	<pl:periodicVariantUnit>Week</pl:periodicVariantUnit>
	<pl:periodicVariantRepetition>2</pl:periodicVariantRepetition>
	<pl:timeScaleWrapBeginIndent>0</pl:timeScaleWrapBeginIndent>
	<pl:timeScaleWrapEndIndent>0</pl:timeScaleWrapEndIndent>
	<pl:timeScale>
		<placement xmlns="http://v8.1c.ru/8.2/data/chart">Top</placement>
		<level xmlns="http://v8.1c.ru/8.2/data/chart">
			<measure>Day</measure>
			<interval>1</interval>
			<show>true</show>
			<line width="1" gap="false">
				<v8ui:style xsi:type="v8ui:ChartLineType">Solid</v8ui:style>
			</line>
			<scaleColor>auto</scaleColor>
			<dayFormatRule>MonthDayWeekDay</dayFormatRule>
			<format>
				<v8:item>
					<v8:lang>#</v8:lang>
					<v8:content>DF="DD"</v8:content>
				</v8:item>
			</format>
			<labels>
				<ticks>0</ticks>
			</labels>
			<backColor>auto</backColor>
			<textColor>auto</textColor>
			<showPereodicalLabels>true</showPereodicalLabels>
		</level>
		<transparent xmlns="http://v8.1c.ru/8.2/data/chart">false</transparent>
		<backColor xmlns="http://v8.1c.ru/8.2/data/chart">auto</backColor>
		<textColor xmlns="http://v8.1c.ru/8.2/data/chart">auto</textColor>
		<currentLevel xmlns="http://v8.1c.ru/8.2/data/chart">0</currentLevel>
	</pl:timeScale>
	<pl:period>
		<pl:begin>2020-01-02T00:00:00</pl:begin>
		<pl:end>2020-01-02T23:59:59</pl:end>
	</pl:period>
	<pl:displayCurrentDate>true</pl:displayCurrentDate>
	<pl:itemsTimeRepresentation>BeginTime</pl:itemsTimeRepresentation>
	<pl:itemsBehaviorWhenSpaceInsufficient>CollapseItems</pl:itemsBehaviorWhenSpaceInsufficient>
	<pl:autoMinColumnWidth>true</pl:autoMinColumnWidth>
	<pl:autoMinRowHeight>true</pl:autoMinRowHeight>
	<pl:minColumnWidth>0</pl:minColumnWidth>
	<pl:minRowHeight>0</pl:minRowHeight>
	<pl:fixDimensionsHeader>auto</pl:fixDimensionsHeader>
	<pl:fixTimeScaleHeader>auto</pl:fixTimeScaleHeader>
	<pl:border width="1">
		<v8ui:style xsi:type="v8ui:ControlBorderType">Single</v8ui:style>
	</pl:border>
	<pl:newItemsTextType>String</pl:newItemsTextType>
</Settings>"#;

fn envelope() -> Envelope {
    Envelope {
        bom: false,
        eol: "\r\n",
        indent_unit: "\t",
        decl: DECL,
        trailing_eol: false,
        escape_gt: true,
        escape_quot: false,
        text_eol: "\n",
    }
}

/// Render an `OutElement` without the XML declaration and with LF line endings.
fn render_body(element: &formats_xml::OutElement) -> String {
    let bytes = render(&envelope(), element);
    let text = String::from_utf8(bytes).expect("utf-8 render");
    let (_, body) = text
        .split_once("\r\n")
        .expect("render carries a declaration line");
    body.replace("\r\n", "\n")
}

fn read_designer(bytes: &str) -> morph1c_core::ir::form::PlannerSettings {
    let doc = formats_xml::parse(bytes.as_bytes()).expect("parse designer settings");
    formats_xml::form::read_designer_planner_settings(&doc.root).expect("read designer settings")
}

fn read_edt(bytes: &str) -> morph1c_core::ir::form::PlannerSettings {
    formats_xml::form::read_planner_sidecar(bytes.as_bytes()).expect("read planner sidecar")
}

#[test]
fn edt_sidecar_writes_designer_dense_block() {
    let model = read_edt(EDT_SPARSE);
    let out = formats_xml::form::write_designer_planner_settings(&model)
        .expect("write designer planner settings");
    assert_eq!(render_body(&out), DESIGNER_DENSE);
}

#[test]
fn designer_dense_block_writes_edt_sparse_sidecar() {
    let model = read_designer(DESIGNER_DENSE);
    let bytes = formats_xml::form::write_planner_sidecar(&model).expect("write planner sidecar");
    let text = String::from_utf8(bytes).expect("utf-8 sidecar");
    assert_eq!(text.replace("\r\n", "\n"), EDT_SPARSE);
}

#[test]
fn both_dialects_read_the_same_dense_model() {
    assert_eq!(read_edt(EDT_SPARSE), read_designer(DESIGNER_DENSE));
}

#[test]
fn unknown_sidecar_node_fails_closed() {
    let broken = EDT_SPARSE.replace(
        "<periodicVariantUnit>Week</periodicVariantUnit>",
        "<periodicVariantUnit>Week</periodicVariantUnit><bogus/>",
    );
    assert!(formats_xml::form::read_planner_sidecar(broken.as_bytes()).is_err());
}

#[test]
fn unknown_sidecar_attribute_fails_closed() {
    let broken = EDT_SPARSE.replace(
        "<periodicVariantUnit>Week</periodicVariantUnit>",
        "<periodicVariantUnit kind=\"odd\">Week</periodicVariantUnit>",
    );
    assert!(formats_xml::form::read_planner_sidecar(broken.as_bytes()).is_err());
}

#[test]
fn unknown_designer_node_fails_closed() {
    let broken = DESIGNER_DENSE.replace(
        "<pl:newItemsTextType>String</pl:newItemsTextType>",
        "<pl:newItemsTextType>String</pl:newItemsTextType><pl:bogus/>",
    );
    let doc = formats_xml::parse(broken.as_bytes()).expect("parse broken designer settings");
    assert!(formats_xml::form::read_designer_planner_settings(&doc.root).is_err());
}

#[test]
fn wrong_designer_settings_namespace_fails_closed() {
    let broken = DESIGNER_DENSE.replace(
        "xmlns:pl=\"http://v8.1c.ru/8.3/data/planner\"",
        "xmlns:pl=\"urn:not-planner\"",
    );
    let doc = formats_xml::parse(broken.as_bytes()).expect("parse broken designer settings");
    assert!(formats_xml::form::read_designer_planner_settings(&doc.root).is_err());
}

/// Real witness pairs captured from the installed-EDT 2026.2 export of a private
/// configuration: `<form>.edt.pnrs` (EDT source, LF-normalized extract) and
/// `<form>.designer.xml` (the Designer `<Settings>` block, LF-normalized extract).
///
/// Both directions must be byte-exact: EDT → dense Designer block and dense
/// Designer block → sparse EDT sidecar.
#[test]
#[ignore = "requires IBCMD_EDT_PLANNER_LAB pointing at <form>.edt.pnrs + <form>.designer.xml pairs"]
fn planner_witness_pairs_are_byte_exact() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("IBCMD_EDT_PLANNER_LAB").expect("IBCMD_EDT_PLANNER_LAB"),
    );
    let mut pairs = 0usize;
    for entry in std::fs::read_dir(&dir).expect("read witness dir") {
        let entry = entry.expect("witness entry");
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("pnrs") {
            continue;
        }
        let stem = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".edt.pnrs"))
            .unwrap_or_else(|| panic!("unexpected sidecar name {:?}", path.file_name()));
        let designer = dir.join(format!("{stem}.designer.xml"));
        let pnrs = std::fs::read_to_string(&path).expect("read EDT witness");
        let dense = std::fs::read_to_string(&designer).expect("read Designer witness");

        // EDT sidecar → dense Designer block (extracted block keeps the form's
        // indentation, so re-nest the depth-0 render under three tabs).
        let model = read_edt(&pnrs);
        let out = formats_xml::form::write_designer_planner_settings(&model).expect("write dense");
        let rendered = render_body(&out);
        let mut lines = rendered.split('\n');
        let mut reindented = String::from(lines.next().expect("root line"));
        for line in lines {
            reindented.push('\n');
            reindented.push_str("\t\t\t");
            reindented.push_str(line);
        }
        assert_eq!(reindented, dense, "{stem}: EDT->Designer block mismatch");

        // Dense Designer block → EDT sidecar.
        let model = read_designer(&dense);
        let bytes = formats_xml::form::write_planner_sidecar(&model).expect("write sidecar");
        let text = String::from_utf8(bytes).expect("utf-8 sidecar");
        assert_eq!(
            text.replace("\r\n", "\n"),
            pnrs,
            "{stem}: Designer->EDT sidecar mismatch"
        );
        pairs += 1;
    }
    assert_eq!(pairs, 6, "expected six planner witness pairs");
}

// ─────────────────────────────────────────────────────────────────────────────────────────
// PIPELINE: whole-config EDT -> XML attaches the sidecar, XML -> EDT re-emits it
// ─────────────────────────────────────────────────────────────────────────────────────────

fn conversion_options() -> ibcmd_edt::ConversionOptions {
    ibcmd_edt::ConversionOptions {
        edt_version: "2026.2.2".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

fn base_xml_tree() -> ibcmd_xml::source_tree::SourceTree {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/empty-xml-8.3.27");
    let source = ibcmd_edt::read_xml_source(dir, ibcmd_edt::ReaderLimits::default()).unwrap();
    let kept: Vec<ibcmd_xml::source_tree::SourceEntry> = source
        .entries()
        .iter()
        .filter(|entry| {
            entry.path().as_str() != "ConfigDumpInfo.xml"
                && !entry.path().as_str().starts_with(".ibcmd-provenance/")
        })
        .cloned()
        .collect();
    ibcmd_xml::source_tree::SourceTree::new(kept).unwrap()
}

const PROBE_CATALOG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="20000000-0000-4000-8000-000000000001">
  <name>PlannerProbe</name>
  <attributes uuid="20000000-0000-4000-8000-000000000002">
    <name>Code</name>
    <type>
      <types>String</types>
      <stringQualifiers>
        <length>9</length>
      </stringQualifiers>
    </type>
  </attributes>
  <forms uuid="20000000-0000-4000-8000-000000000003">
    <name>PlannerForm</name>
    <usePurposes>PersonalComputer</usePurposes>
  </forms>
</mdclass:Catalog>
"#;

const PROBE_FORM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<form:Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:form="http://g5.1c.ru/v8/dt/form">
  <title>
    <key>ru</key>
    <value>PlannerForm</value>
  </title>
  <attributes>
    <name>Планировщик</name>
    <id>1</id>
    <valueType>
      <types>Planner</types>
    </valueType>
    <view>
      <common>true</common>
    </view>
    <edit>
      <common>true</common>
    </edit>
    <extInfo xsi:type="form:PlannerExtInfo"/>
  </attributes>
</form:Form>
"#;

fn planner_project() -> ibcmd_edt::Project {
    let options = conversion_options();
    let conversion = ibcmd_edt::xml_to_edt(&base_xml_tree(), &options).unwrap();
    let mut all: Vec<ibcmd_xml::source_tree::SourceEntry> = conversion
        .tree
        .entries()
        .iter()
        .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
        .cloned()
        .collect();
    for (path, body) in [
        ("src/Catalogs/PlannerProbe/PlannerProbe.mdo", PROBE_CATALOG),
        (
            "src/Catalogs/PlannerProbe/Forms/PlannerForm/Form.form",
            PROBE_FORM,
        ),
        (
            "src/Catalogs/PlannerProbe/Forms/PlannerForm/Attributes/Планировщик/ExtInfo/PlannerSettings.pnrs",
            EDT_SPARSE,
        ),
    ] {
        all.push(
            ibcmd_xml::source_tree::SourceEntry::from_bytes(
                ibcmd_xml::source_tree::SourcePath::new(path).unwrap(),
                body.as_bytes().to_vec(),
            )
            .unwrap(),
        );
    }
    ibcmd_edt::Project::from_tree(ibcmd_xml::source_tree::SourceTree::new(all).unwrap()).unwrap()
}

#[test]
fn pipeline_edt_to_xml_emits_dense_planner_settings() {
    let project = planner_project();
    let options = conversion_options();
    let conversion = ibcmd_edt::edt_to_xml(&project, &options).expect("edt -> xml");
    let form = conversion
        .tree
        .entries()
        .iter()
        .find(|entry| {
            entry.path().as_str() == "Catalogs/PlannerProbe/Forms/PlannerForm/Ext/Form.xml"
        })
        .expect("converted planner form");
    let text = std::str::from_utf8(form.bytes()).expect("utf-8 form");
    // The form body nests the attribute's Settings block at three tabs; re-nest the
    // depth-0 dense render accordingly (every line of the block gains the outer indent).
    let rendered = render_body(
        &formats_xml::form::write_designer_planner_settings(&read_edt(EDT_SPARSE)).unwrap(),
    );
    let mut expected = String::new();
    for line in rendered.split('\n') {
        expected.push_str("\t\t\t");
        expected.push_str(line);
        expected.push('\n');
    }
    assert!(
        text.replace("\r\n", "\n").contains(&expected),
        "dense planner block missing; expected:\n{expected}"
    );
}

#[test]
fn pipeline_xml_to_edt_re_emits_planner_sidecar() {
    let project = planner_project();
    let options = conversion_options();
    let conversion = ibcmd_edt::edt_to_xml(&project, &options).expect("edt -> xml");
    let back = ibcmd_edt::xml_to_edt(&conversion.tree, &options).expect("xml -> edt");
    let sidecar = back
        .tree
        .entries()
        .iter()
        .find(|entry| {
            entry.path().as_str()
                == "src/Catalogs/PlannerProbe/Forms/PlannerForm/Attributes/Планировщик/ExtInfo/PlannerSettings.pnrs"
        })
        .expect("re-emitted planner sidecar");
    let text = std::str::from_utf8(sidecar.bytes()).expect("utf-8 sidecar");
    assert_eq!(text.replace("\r\n", "\n"), EDT_SPARSE);
}
