use formats_xml::link_by_type::{self, LinkByTypeDialect};
use morph1c_core::{engine::Decoded, ir::PropertyValue};
use morph1c_pipeline::{Format, registry::FormatRegistry};

const PATH: &str = "ExchangePlan.SamplePlan.TabularSection.Rows.Attribute.Key";

fn edt(path: &str, item: Option<i64>) -> String {
    let item = item
        .map(|n| format!("<linkItem>{n}</linkItem>"))
        .unwrap_or_default();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:ExchangePlan xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:core="http://g5.1c.ru/v8/dt/mcore" xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="11111111-2222-4333-8444-555555555551">
<name>SamplePlan</name><useStandardCommands>true</useStandardCommands>
<codeLength>9</codeLength><descriptionLength>25</descriptionLength><codeAllowedLength>Variable</codeAllowedLength>
<tabularSections uuid="11111111-2222-4333-8444-555555555553"><name>Rows</name>
<attributes uuid="11111111-2222-4333-8444-555555555552"><name>Key</name><type><types>Boolean</types></type>
<linkByType>{item}<field>{path}</field></linkByType>
</attributes></tabularSections></mdclass:ExchangePlan>"#
    )
}

fn designer(path: &str, item: i64) -> String {
    let source = FormatRegistry::for_format(Format::Edt).unwrap();
    let target = FormatRegistry::for_format(Format::Designer).unwrap();
    let object =
        (source.get("ExchangePlan").unwrap().read)(edt(PATH, Some(item)).as_bytes()).unwrap();
    String::from_utf8((target.get("ExchangePlan").unwrap().write)(&object).unwrap())
        .unwrap()
        .replace(PATH, path)
}

#[test]
fn both_readers_reject_non_reversible_paths_before_ir() {
    let edt_reg = FormatRegistry::for_format(Format::Edt).unwrap();
    let des_reg = FormatRegistry::for_format(Format::Designer).unwrap();
    for suffix in ["2", "0", "02", "+2", "-2", "9223372036854775807"] {
        let literal = format!("{PATH}#LinkItem#{suffix}");
        for source in [edt(&literal, None), edt(&literal, Some(0))] {
            let error = (edt_reg.get("ExchangePlan").unwrap().read)(source.as_bytes())
                .expect_err("ambiguous path must never enter IR");
            assert!(error.contains(&literal), "{error}");
        }
        let error = (des_reg.get("ExchangePlan").unwrap().read)(designer(&literal, 0).as_bytes())
            .expect_err("ambiguous path must never enter IR");
        assert!(error.contains(&literal), "{error}");
    }
}

#[test]
fn valid_pairs_roundtrip_without_provenance_in_both_directions() {
    let edt_reg = FormatRegistry::for_format(Format::Edt).unwrap();
    let des_reg = FormatRegistry::for_format(Format::Designer).unwrap();
    for item in [0, 2] {
        for (src, dst, input) in [
            (&edt_reg, &des_reg, edt(PATH, Some(item))),
            (&edt_reg, &des_reg, edt(PATH, (item != 0).then_some(item))),
            (&des_reg, &edt_reg, designer(PATH, item)),
        ] {
            let mut object = (src.get("ExchangePlan").unwrap().read)(input.as_bytes()).unwrap();
            fn clear_source(object: &mut morph1c_core::ir::MetadataObject) {
                object.source_extensions = Default::default();
                for child in &mut object.children {
                    clear_source(child);
                }
            }
            clear_source(&mut object);
            let bytes = (dst.get("ExchangePlan").unwrap().write)(&object).unwrap();
            let readback = (dst.get("ExchangePlan").unwrap().read)(&bytes).unwrap();
            assert_eq!(
                object.children[0].children[0].properties,
                readback.children[0].children[0].properties
            );
            let back =
                String::from_utf8((src.get("ExchangePlan").unwrap().write)(&readback).unwrap())
                    .unwrap();
            assert!(back.contains(PATH));
            let raw = PropertyValue::Str(link_by_type::pack_payload(PATH, item));
            for dialect in [LinkByTypeDialect::Edt, LinkByTypeDialect::Designer] {
                let (ns, tag) = match dialect {
                    LinkByTypeDialect::Edt => ("", "linkByType"),
                    LinkByTypeDialect::Designer => ("", "LinkByType"),
                };
                let out = link_by_type::encode(dialect, ns, tag, &raw).unwrap();
                assert_eq!(
                    out.children.last().unwrap().text,
                    Some(if matches!(dialect, LinkByTypeDialect::Edt) {
                        PATH.to_owned()
                    } else {
                        item.to_string()
                    })
                );
            }
        }
    }
}

#[test]
fn writer_rejects_noncanonical_ir_instead_of_changing_the_pair() {
    for payload in [
        format!("{PATH}#LinkItem#0"),
        format!("{PATH}#LinkItem#02"),
        format!("{PATH}#LinkItem#+2"),
        "#LinkItem#2".into(),
    ] {
        for dialect in [LinkByTypeDialect::Edt, LinkByTypeDialect::Designer] {
            let error = link_by_type::encode(
                dialect,
                "",
                "LinkByType",
                &PropertyValue::Str(payload.clone()),
            )
            .expect_err("writer must refuse a lossy payload");
            assert!(error.contains(&payload), "{error}");
        }
    }
}

#[test]
fn designer_still_requires_link_item_and_empty_hosts_stay_empty() {
    let reg = FormatRegistry::for_format(Format::Designer).unwrap();
    let xml = designer(PATH, 0).replace("<xr:LinkItem>0</xr:LinkItem>", "");
    assert!((reg.get("ExchangePlan").unwrap().read)(xml.as_bytes()).is_err());
    for (dialect, xml) in [
        (LinkByTypeDialect::Edt, "<linkByType/>"),
        (LinkByTypeDialect::Designer, "<LinkByType/>"),
    ] {
        let doc = formats_xml::parse(xml.as_bytes()).unwrap();
        assert!(
            matches!(link_by_type::decode(dialect, &doc.root), Decoded::Present(PropertyValue::Str(s)) if s.is_empty())
        );
    }
}

#[test]
fn whole_tree_conversion_rejects_before_producing_an_output_tree() {
    use ibcmd_edt::{
        ConversionOptions, Project, ReaderLimits, edt_to_xml, read_xml_source, xml_to_edt,
    };
    use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/subsystem-ci/src");
    let base = read_xml_source(fixture, ReaderLimits::default()).unwrap();
    let options = ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.21".into(),
        runtime_version: Some("8.5.1".into()),
    };
    let tree = |plan: String| {
        let mut entries: Vec<_> = base
            .entries()
            .iter()
            .filter(|entry| entry.path().as_str() != "ConfigDumpInfo.xml")
            .map(|entry| {
                if entry.path().as_str() == "Configuration.xml" {
                    let text = std::str::from_utf8(entry.bytes()).unwrap().replace(
                        "</ChildObjects>",
                        "<ExchangePlan>SamplePlan</ExchangePlan></ChildObjects>",
                    );
                    SourceEntry::from_bytes(entry.path().clone(), text.into_bytes()).unwrap()
                } else {
                    entry.clone()
                }
            })
            .collect();
        entries.push(
            SourceEntry::from_bytes(
                SourcePath::new("ExchangePlans/SamplePlan.xml").unwrap(),
                plan.into_bytes(),
            )
            .unwrap(),
        );
        SourceTree::new(entries).unwrap()
    };
    let literal = format!("{PATH}#LinkItem#2");
    let error = xml_to_edt(&tree(designer(&literal, 0)), &options)
        .unwrap_err()
        .to_string();
    assert!(error.contains(&literal), "{error}");
    let valid = xml_to_edt(&tree(designer(PATH, 0)), &options).unwrap().tree;
    for leading in [None, Some(0)] {
        let entries = valid
            .entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .map(|entry| {
                if entry.path().as_str().ends_with("/SamplePlan.mdo") {
                    SourceEntry::from_bytes(
                        entry.path().clone(),
                        edt(&literal, leading).into_bytes(),
                    )
                    .unwrap()
                } else {
                    entry.clone()
                }
            })
            .collect();
        let project = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
        let error = edt_to_xml(&project, &options).unwrap_err().to_string();
        assert!(error.contains(&literal), "{error}");
    }
}
