use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use ibcmd_cf::payload::{PayloadEncoding, encode_payload};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    bodies_flowchart::{
        GraphicalLayout, flowchart_path, flowchart_row, graphical_schema_row,
        process_flowchart_route, template_body_path, validate_graphical_template,
    },
    brace::Brace,
};
use ibcmd_v8::{
    format15::Container,
    writer::{Format15Document, write_format15_to_vec},
};
use sha2::{Digest, Sha256};

use crate::common;

const FLOWCHART_REL_PATH: &str = "BusinessProcesses/ExampleProcess/Ext/Flowchart.xml";

fn export_8327(input: &Path, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(input)
        .arg(out)
        .args([
            "--platform",
            "8.3.27",
            "--no-prompt",
            "--report-endpoint",
            "off",
        ])
        .output()
        .expect("run ibcmd-rs cf export")
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn mutate_flowchart_cf(base_fixture: &str, replace_from: &str, replace_to: &str) -> Vec<u8> {
    let raw = fs::read(common::fixture(base_fixture)).expect("read base fixture");
    let container = Container::parse(&raw).expect("parse format15 container");
    let mut doc = Format15Document::from_container(&container);
    let mut mutated = false;
    for (element, target) in container.elements.iter().zip(doc.elements.iter_mut()) {
        if element.name.ends_with(".7") {
            let compressed = element.data.as_ref().expect("flowchart stream data");
            let inflated =
                ibcmd_1c_vocab::inflate_raw_deflate(compressed).expect("inflate flowchart stream");
            let text = String::from_utf8(inflated).expect("utf-8 flowchart stream");
            assert!(
                text.contains(replace_from),
                "expected pattern {replace_from:?} in {base_fixture}"
            );
            let replaced = text.replacen(replace_from, replace_to, 1);
            let recompressed = encode_payload(
                PayloadEncoding::RawDeflate,
                replaced.as_bytes(),
                ResourceLimits::default(),
            )
            .expect("re-deflate flowchart stream");
            target.data = Some(recompressed);
            mutated = true;
        }
    }
    assert!(mutated, "no .7 flowchart entry found in {base_fixture}");
    write_format15_to_vec(&doc).expect("write mutated cf")
}

#[test]
fn issue_1288_exports_legacy_style_v6_and_empty_picture_v3() {
    let expected_digests = [
        (
            "modern.cf",
            "7be8966c754e5457ba24fc5fefd224c1735fb232d541875c87b36e8b1cb57d3b",
        ),
        (
            "style6.cf",
            "667cbc83a64ac1a012dd404e4a91cd460eaf5ce5acb76e0424bab1a743bf92b3",
        ),
        (
            "picture3.cf",
            "edabe0da77bec5db4d0e07f53e85b4c12f934da79acf33b3a46552e70d618f3f",
        ),
        (
            "both.cf",
            "9a091f2fc53e40baf8a832b924a41372d3b5b30f3f8ff6fc2d4f2da7dd12471d",
        ),
    ];

    let scratch = common::temp_dir("v009-flowchart-1288");
    fs::create_dir(&scratch).unwrap();

    let mut exported = Vec::new();
    for (name, digest) in expected_digests {
        let cf_path = common::fixture(&format!("flowchart_legacy/{name}"));
        let bytes = fs::read(&cf_path).unwrap();
        assert_eq!(
            sha256_hex(&bytes),
            digest,
            "clean-room fixture {name} digest must match issue #1288"
        );
        let out_dir = scratch.join(name.trim_end_matches(".cf"));
        let output = export_8327(&cf_path, &out_dir);
        assert!(
            output.status.success(),
            "{name} export failed ({:?}):\nstdout: {}\nstderr: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        let flowchart_path = out_dir.join(FLOWCHART_REL_PATH);
        let xml = fs::read_to_string(&flowchart_path)
            .unwrap_or_else(|err| panic!("missing {FLOWCHART_REL_PATH} for {name}: {err}"));
        exported.push((name, xml));
    }

    let modern_xml = &exported[0].1;
    assert!(modern_xml.contains(r#"<Start id="1" uuid="49424fd2-5d82-5dcb-81d7-7e952513802b">"#));
    assert!(modern_xml.contains("<Name>Point</Name>"));
    assert!(modern_xml.contains(r#"<Location top="10" left="10" bottom="50" right="90"/>"#));
    assert!(modern_xml.contains("<Picture/>"));
    assert!(modern_xml.contains("<BackColor>auto</BackColor>"));
    assert!(modern_xml.contains("<HorizontalAlign>Center</HorizontalAlign>"));
    assert!(modern_xml.contains("<VerticalAlign>Center</VerticalAlign>"));

    for (name, xml) in &exported[1..] {
        assert_eq!(
            xml, modern_xml,
            "{name} must export identically to modern.cf"
        );
    }
}

#[test]
fn issue_1289_exports_landscape_page_orientation() {
    let expected_digests = [
        (
            "portrait.cf",
            "0ead6e7ec1d59fbf942cbf676efd6be8c7c612a55497fa897b09a02b0dfe6585",
        ),
        (
            "landscape.cf",
            "e98e7beaad5829f1cc2316d473dd7fdc23d245673206e0422614cc4e08eb565e",
        ),
    ];

    let scratch = common::temp_dir("v009-flowchart-1289");
    fs::create_dir(&scratch).unwrap();

    let mut xmls = Vec::new();
    for (name, digest) in expected_digests {
        let cf_path = common::fixture(&format!("flowchart_legacy/{name}"));
        let bytes = fs::read(&cf_path).unwrap();
        assert_eq!(
            sha256_hex(&bytes),
            digest,
            "clean-room fixture {name} digest must match issue #1289"
        );
        let out_dir = scratch.join(name.trim_end_matches(".cf"));
        let output = export_8327(&cf_path, &out_dir);
        assert!(
            output.status.success(),
            "{name} export failed ({:?}):\nstdout: {}\nstderr: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        let xml = fs::read_to_string(out_dir.join(FLOWCHART_REL_PATH)).unwrap();
        xmls.push(xml);
    }

    let portrait_xml = &xmls[0];
    let landscape_xml = &xmls[1];
    assert!(portrait_xml.contains("<PageOrientation>Portrait</PageOrientation>"));
    assert!(portrait_xml.contains("<Items/>"));
    assert!(landscape_xml.contains("<PageOrientation>Landscape</PageOrientation>"));
    assert!(landscape_xml.contains("<Items/>"));
    assert_eq!(
        landscape_xml.replace(
            "<PageOrientation>Landscape</PageOrientation>",
            "<PageOrientation>Portrait</PageOrientation>"
        ),
        *portrait_xml,
        "landscape.cf must preserve every other print parameter identically to portrait.cf"
    );
}

#[test]
fn flowchart_export_fails_closed_with_diagnostics_on_invalid_variants() {
    let scratch = common::temp_dir("v009-flowchart-negative");
    fs::create_dir(&scratch).unwrap();

    let cases = [
        (
            "bad-orientation-3",
            "flowchart_legacy/landscape.cf",
            r#"1,{"N",2}"#,
            r#"1,{"N",3}"#,
            &["key 1", "value 3"][..],
        ),
        (
            "bad-orientation-0",
            "flowchart_legacy/landscape.cf",
            r#"1,{"N",2}"#,
            r#"1,{"N",0}"#,
            &["key 1", "value 0"][..],
        ),
        (
            "unknown-print-key",
            "flowchart_legacy/landscape.cf",
            r#"15,{"N",7}"#,
            r#"99,{"N",5}"#,
            &["key 99", "value 5"][..],
        ),
        (
            "style6-with-14-fields",
            "flowchart_legacy/modern.cf",
            "{7,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0,0}",
            "{6,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0,0}",
            &["version 6", "14 fields"][..],
        ),
        (
            "style7-with-13-fields",
            "flowchart_legacy/modern.cf",
            "{7,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0,0}",
            "{7,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0}",
            &["version 7", "13 fields"][..],
        ),
        (
            "style5-unknown-version",
            "flowchart_legacy/style6.cf",
            "{6,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0}",
            "{5,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0}",
            &["version 5", "13 fields"][..],
        ),
        (
            "style7-nonzero-reserved",
            "flowchart_legacy/modern.cf",
            "{7,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0,0}",
            "{7,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0,1}",
            &["reserved value 1"][..],
        ),
        (
            "picture3-with-9-fields",
            "flowchart_legacy/modern.cf",
            r#"{4,0,{0},"",-1,-1,1,0,""}"#,
            r#"{3,0,{0},"",-1,-1,1,0,""}"#,
            &["version 3", "9 fields"][..],
        ),
        (
            "picture4-with-8-fields",
            "flowchart_legacy/modern.cf",
            r#"{4,0,{0},"",-1,-1,1,0,""}"#,
            r#"{4,0,{0},"",-1,-1,1,0}"#,
            &["version 4", "8 fields"][..],
        ),
        (
            "picture2-unknown-version",
            "flowchart_legacy/picture3.cf",
            r#"{3,0,{0},"",-1,-1,1,0}"#,
            r#"{2,0,{0},"",-1,-1,1,0}"#,
            &["version 2", "8 fields"][..],
        ),
        (
            "picture3-ref-rejected",
            "flowchart_legacy/modern.cf",
            r#"{4,0,{0},"",-1,-1,1,0,""}"#,
            r#"{3,1,{0,11111111-1111-4111-8111-111111111111},"",-1,-1,1,0,""}"#,
            &["version 3", "9 fields"][..],
        ),
    ];

    for (case_name, fixture, from, to, expected_fragments) in cases {
        let mutated = mutate_flowchart_cf(fixture, from, to);
        let cf_path = scratch.join(format!("{case_name}.cf"));
        let out_dir = scratch.join(format!("out-{case_name}"));
        fs::write(&cf_path, mutated).unwrap();

        let output = export_8327(&cf_path, &out_dir);
        assert!(
            !output.status.success(),
            "negative case {case_name} unexpectedly succeeded"
        );
        assert!(
            !out_dir.join(FLOWCHART_REL_PATH).exists(),
            "negative case {case_name} must not emit Flowchart.xml"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        for fragment in expected_fragments {
            assert!(
                stderr.contains(fragment),
                "negative case {case_name} stderr missing {fragment:?}:\n{stderr}"
            );
        }
    }
}

#[test]
fn stored_validators_and_writer_handle_legacy_style_picture_and_landscape() {
    let scheme = |orientation: i64| {
        format!(
            "{{1,{{3,3,{{-10}}}},1,20,20,3,7,1,{{\"N\",{orientation}}},6,{{\"N\",10}},7,{{\"N\",10}},8,{{\"N\",10}},9,{{\"N\",10}},13,{{\"N\",0}},16,{{\"N\",0}}}}"
        )
    };
    let style_v7 = "{7,{3,4,{0}},{3,3,{-22}},{3,3,{-3}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0,0}";
    let style_v6 = "{6,{3,4,{0}},{3,3,{-22}},{3,3,{-3}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0}";
    let pic_v4 = r#"{4,0,{0},"",-1,-1,1,0,""}"#;
    let pic_v3 = r#"{3,0,{0},"",-1,-1,1,0}"#;

    let template_body = |orientation: i64, style: &str, pic: &str| {
        let dec = format!(
            "{{{{4,1,{{1,0}},\"Dec\",0}},2,{{{{{style},6,0,0,100,40,4,{pic},0,11,0,0}}}}}}"
        );
        format!("{{5,{{{}}},1,0,{dec},1}}", scheme(orientation))
    };

    for (orientation, style, pic) in [
        (1, style_v7, pic_v4),
        (2, style_v7, pic_v4),
        (1, style_v6, pic_v4),
        (1, style_v7, pic_v3),
        (2, style_v6, pic_v3),
    ] {
        let body = template_body(orientation, style, pic);
        validate_graphical_template(body.as_bytes(), GraphicalLayout::Legacy)
            .unwrap_or_else(|err| panic!("expected valid template (o={orientation}): {err:#}"));
    }

    let bad_orientation = validate_graphical_template(
        template_body(3, style_v7, pic_v4).as_bytes(),
        GraphicalLayout::Legacy,
    )
    .unwrap_err()
    .to_string();
    assert!(bad_orientation.contains("key 1") && bad_orientation.contains("value 3"));

    assert!(
        validate_graphical_template(
            template_body(
                1,
                "{6,{3,4,{0}},{3,3,{-22}},{3,3,{-3}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0,0}",
                pic_v4
            )
            .as_bytes(),
            GraphicalLayout::Legacy,
        )
        .is_err()
    );
    assert!(
        validate_graphical_template(
            template_body(1, style_v7, r#"{3,0,{0},"",-1,-1,1,0,""}"#).as_bytes(),
            GraphicalLayout::Legacy,
        )
        .is_err()
    );

    let border = "{4,0,{0},1,1,0,e45c0cd8-a878-4bcb-8e1a-af934481e1cc,0}";
    let route_body = |orientation: i64, style: &str, pic: &str| {
        let head = "{{4,1,{1,0},\"Start\",1},4,49424fd2-5d82-5dcb-81d7-7e952513802b,0}";
        let shape = format!("{{{{{{{style},5,10,10,90,50,0,4,{pic},{border}}},1}}}}");
        format!(
            "{{5,{{{}}},1,2,{{{head},2,{shape},{{0}}}},1}}",
            scheme(orientation)
        )
    };

    for (orientation, style, pic) in [
        (1, style_v7, pic_v4),
        (2, style_v7, pic_v4),
        (1, style_v6, pic_v4),
        (1, style_v7, pic_v3),
        (2, style_v6, pic_v3),
    ] {
        let parsed = process_flowchart_route(route_body(orientation, style, pic).as_bytes())
            .unwrap_or_else(|err| panic!("expected valid route (o={orientation}): {err:#}"));
        assert_eq!(parsed.points.len(), 1);
    }

    let bad_route_orientation = process_flowchart_route(route_body(3, style_v7, pic_v4).as_bytes())
        .err()
        .expect("invalid route orientation must fail")
        .to_string();
    assert!(bad_route_orientation.contains("key 1") && bad_route_orientation.contains("value 3"));

    assert!(
        process_flowchart_route(
            route_body(
                1,
                "{7,{3,4,{0}},{3,3,{-22}},{3,3,{-3}},{7,3,0,1,100},{1,0},1,1,1,0,0,0,0}",
                pic_v4
            )
            .as_bytes(),
        )
        .is_err()
    );
    assert!(
        process_flowchart_route(route_body(1, style_v7, r#"{4,0,{0},"",-1,-1,1,0}"#).as_bytes(),)
            .is_err()
    );

    // Round-trip writer: <PageOrientation>Landscape</PageOrientation> -> 1,{"N",2}.
    let scratch = common::temp_dir("v009-flowchart-writer");
    let bp_xml = scratch.join("BusinessProcesses/ExampleProcess.xml");
    let bp_chart = flowchart_path(&bp_xml);
    fs::create_dir_all(bp_chart.parent().unwrap()).unwrap();
    let tpl_xml = scratch.join("CommonTemplates/Scheme.xml");
    let tpl_body = template_body_path(&tpl_xml);
    fs::create_dir_all(tpl_body.parent().unwrap()).unwrap();

    let xml_for = |orientation: &str| {
        format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
                "<GraphicalSchema xmlns=\"http://v8.1c.ru/8.3/xcf/scheme\" version=\"2.20\">\r\n",
                "\t<BackColor>auto</BackColor>\r\n",
                "\t<GridEnabled>true</GridEnabled>\r\n",
                "\t<DrawGridMode>Lines</DrawGridMode>\r\n",
                "\t<GridHorizontalStep>20</GridHorizontalStep>\r\n",
                "\t<GridVerticalStep>20</GridVerticalStep>\r\n",
                "\t<PrintParameters>\r\n",
                "\t\t<PageOrientation>{orientation}</PageOrientation>\r\n",
                "\t\t<TopMargin>10</TopMargin>\r\n",
                "\t\t<LeftMargin>10</LeftMargin>\r\n",
                "\t\t<BottomMargin>10</BottomMargin>\r\n",
                "\t\t<RightMargin>10</RightMargin>\r\n",
                "\t\t<BlackAndWhite>false</BlackAndWhite>\r\n",
                "\t\t<FitPageMode>Auto</FitPageMode>\r\n",
                "\t</PrintParameters>\r\n",
                "\t<Items/>\r\n",
                "</GraphicalSchema>"
            ),
            orientation = orientation
        )
    };

    for (orientation, expected_code) in [("Portrait", 1_i64), ("Landscape", 2_i64)] {
        let xml = xml_for(orientation);
        fs::write(&bp_chart, &xml).unwrap();
        fs::write(&tpl_body, &xml).unwrap();
        let context = DescriptorContext::with_files(&scratch, "2.20", &[]).unwrap();
        let bp_row = flowchart_row(&bp_xml, &context).unwrap().unwrap();
        let tpl_row = graphical_schema_row(&tpl_xml, &context).unwrap().unwrap();
        assert_eq!(bp_row.at(&[1, 0, 7]).unwrap(), &Brace::num(1));
        assert_eq!(
            bp_row.at(&[1, 0, 8]).unwrap(),
            &Brace::List(vec![Brace::str("N"), Brace::num(expected_code)])
        );
        assert_eq!(bp_row, tpl_row);
    }

    fs::write(&bp_chart, xml_for("Diagonal")).unwrap();
    let context = DescriptorContext::with_files(&scratch, "2.20", &[]).unwrap();
    assert!(flowchart_row(&bp_xml, &context).is_err());
}
