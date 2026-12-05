use formats_xml::{
    emit::{Envelope, OutElement, render},
    std_attrs_generic::{self, GenDialect},
};
use morph1c_core::{
    engine::Decoded,
    ir::PropertyValue,
    spec::{common::StdAttrsVariant, metadata::exchange_plan::STD_ATTRS},
    version::FormatVersion,
};

const NAMES: [&str; 8] = [
    "ExchangeDate",
    "ThisNode",
    "ReceivedNo",
    "SentNo",
    "Ref",
    "DeletionMark",
    "Description",
    "Code",
];

fn edt_source(names: &[&str]) -> Vec<u8> {
    let mut xml = String::from(
        "<root xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:core=\"http://g5.1c.ru/v8/dt/core\">",
    );
    for name in names {
        let full_text = if *name == "Description" {
            "<fullTextSearch>Use</fullTextSearch>"
        } else {
            ""
        };
        xml.push_str(&format!(
            "<standardAttributes><dataHistory>Use</dataHistory><name>{name}</name><fillValue xsi:type=\"core:UndefinedValue\"/>{full_text}<minValue xsi:type=\"core:UndefinedValue\"/><maxValue xsi:type=\"core:UndefinedValue\"/></standardAttributes>"
        ));
    }
    xml.push_str("</root>");
    xml.into_bytes()
}

fn decode(dialect: GenDialect, bytes: &[u8], version: FormatVersion) -> Decoded {
    let source = formats_xml::parse(bytes).unwrap();
    std_attrs_generic::decode(
        dialect,
        &STD_ATTRS,
        StdAttrsVariant::Root,
        &source.root,
        version,
    )
}

fn present(decoded: Decoded) -> PropertyValue {
    match decoded {
        Decoded::Present(value) => value,
        Decoded::Error(error) => panic!("{error}"),
        _ => panic!("standard attributes absent"),
    }
}

fn emit_root(dialect: GenDialect, value: &PropertyValue, version: FormatVersion) -> OutElement {
    let items = std_attrs_generic::emit(dialect, &STD_ATTRS, StdAttrsVariant::Root, value, version)
        .unwrap();
    let mut root = OutElement::branch("", "root");
    for (prefix, uri) in [
        ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
        ("core", "http://g5.1c.ru/v8/dt/core"),
        ("xr", "http://v8.1c.ru/8.3/xcf/readable"),
        ("v8", "http://v8.1c.ru/8.1/data/core"),
    ] {
        root.attrs.push((format!("xmlns:{prefix}"), uri.to_owned()));
    }
    if dialect == GenDialect::Designer {
        let mut props = OutElement::branch("", "Properties");
        props.children = items;
        let mut plan = OutElement::branch("", "ExchangePlan");
        plan.children.push(props);
        root.children.push(plan);
    } else {
        root.children = items;
    }
    root
}

fn render_root(root: &OutElement) -> Vec<u8> {
    render(
        &Envelope {
            bom: false,
            eol: "\n",
            indent_unit: "  ",
            decl: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
            trailing_eol: true,
            escape_gt: true,
            escape_quot: false,
            text_eol: "\n",
        },
        root,
    )
}

#[test]
fn seven_and_eight_attrs_round_trip_in_both_dialects() {
    for version in [FormatVersion::new(2, 20), FormatVersion::new(2, 21)] {
        for names in [&NAMES[..], &NAMES[1..]] {
            let value = present(decode(GenDialect::Edt, &edt_source(names), version));
            for dialect in [GenDialect::Edt, GenDialect::Designer] {
                let root = emit_root(dialect, &value, version);
                let emitted = render_root(&root);
                let xml = String::from_utf8(emitted.clone()).unwrap();
                assert_eq!(xml.contains("ExchangeDate"), names.len() == 8);
                assert!(xml.contains("ThisNode"));
                assert_eq!(present(decode(dialect, &emitted, version)), value);
            }
        }
    }
}

#[test]
fn unsupported_counts_and_wrong_names_are_rejected() {
    let version = FormatVersion::new(2, 21);
    for names in [&NAMES[..6], &NAMES[..7]] {
        assert!(matches!(
            decode(GenDialect::Edt, &edt_source(names), version),
            Decoded::Error(_)
        ));
    }
    let mut reordered = NAMES;
    reordered.swap(1, 2);
    assert!(matches!(
        decode(GenDialect::Edt, &edt_source(&reordered), version),
        Decoded::Error(_)
    ));

    let value = present(decode(GenDialect::Edt, &edt_source(&NAMES), version));
    let mut designer = emit_root(GenDialect::Designer, &value, version);
    let attrs = &mut designer.children[0].children[0].children[0].children;
    attrs.remove(1); // Seven attributes, but the omitted attribute is not ExchangeDate.
    assert!(matches!(
        decode(GenDialect::Designer, &render_root(&designer), version),
        Decoded::Error(_)
    ));
    let attrs = &mut designer.children[0].children[0].children[0].children;
    attrs.pop();
    assert!(matches!(
        decode(GenDialect::Designer, &render_root(&designer), version),
        Decoded::Error(_)
    ));
}
