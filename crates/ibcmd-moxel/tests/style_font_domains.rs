use std::collections::BTreeMap;

use ibcmd_moxel::{parse_moxel_font, push_moxel_font_xml, with_v85_style_fonts_by_code};

fn font_xml(reference: &str) -> Option<String> {
    let font = parse_moxel_font(&format!("{{7,2,0,{reference},1,100}}"), &BTreeMap::new())?;
    let mut xml = String::new();
    push_moxel_font_xml(&mut xml, &font);
    Some(xml)
}

#[test]
fn style_font_reader_names_only_its_measured_domain() {
    for (code, name) in [
        (-20, "TextFont"),
        (-30, "SmallTextFont"),
        (-31, "NormalTextFont"),
        (-32, "LargeTextFont"),
        (-33, "ExtraLargeTextFont"),
        (-50, "TitleLevel3"),
        (-51, "TitleLevel4"),
        (-52, "TitleLevel5"),
        (-53, "TextLevel1"),
        (-54, "TextLevel2"),
        (-55, "TextLevel3"),
        (-56, "SubtitleLevel1"),
        (-59, "TitleLevel2"),
    ] {
        assert_eq!(
            font_xml(&format!("{{{code}}}")),
            Some(format!(
                "\t<font ref=\"style:{name}\" kind=\"StyleItem\"/>\r\n"
            )),
            "{code}"
        );
    }
    // These are known fonts globally, but the spreadsheet reader preserves
    // their numeric reference, just as it preserves unknown negative codes.
    for code in [-48, -57, -1, -18, -999, i32::MIN] {
        assert_eq!(
            font_xml(&format!("{{{code}}}")),
            Some(format!("\t<font ref=\"{code}\" kind=\"StyleItem\"/>\r\n")),
            "{code}"
        );
    }
}

#[test]
fn style_font_reader_keeps_lexical_and_tuple_admission() {
    for (reference, emitted) in [
        ("{ -20 }", "style:TextFont"),
        ("{-020}", "-20"),
        ("{-00050}", "-50"),
        ("{-00048}", "-48"),
        ("{-0999}", "-999"),
    ] {
        assert_eq!(
            font_xml(reference),
            Some(format!(
                "\t<font ref=\"{emitted}\" kind=\"StyleItem\"/>\r\n"
            )),
            "{reference}"
        );
    }
    for reference in [
        "{}",
        "{0}",
        "{-0}",
        "{+0}",
        "{20}",
        "{+20}",
        "{+-20}",
        "{--20}",
        "{\"-20\"}",
        "{- 20}",
        "{-2147483649}",
        "{-20,0}",
        "{-20,{0}}",
        "{0,-20}",
        "{0,00000000-0000-0000-0000-000000000000,0}",
    ] {
        assert_eq!(font_xml(reference), None, "{reference}");
    }
    let uuid = "12345678-1234-1234-1234-123456789abc";
    let refs = BTreeMap::from([(uuid.to_owned(), "StyleItem.TitleLevel1".to_owned())]);
    let font = parse_moxel_font(&format!("{{7,2,0,{{0,{uuid}}},1,100}}"), &refs).unwrap();
    assert_eq!(font.ref_name.as_deref(), Some("style:TitleLevel1"));
    assert!(parse_moxel_font(&format!("{{7,2,0,{{0,{uuid}}},1,100}}"), &BTreeMap::new()).is_none());
}

#[test]
fn style_font_dialect_conversion_preserves_the_complete_document() {
    let input = concat!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<document xmlns=\"http://v8.1c.ru/8.2/data/spreadsheet\">\r\n",
        "\t<font ref=\"style:TitleLevel2\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TitleLevel3\" height=\"12\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TitleLevel4\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TitleLevel5\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TextLevel1\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TextLevel2\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TextLevel3\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:SubtitleLevel1\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TextFont\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:SmallTextFont\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:NormalTextFont\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:LargeTextFont\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:ExtraLargeTextFont\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:TitleLevel1\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:SubtitleLevel2\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"style:CustomFont\" kind=\"StyleItem\"/>\r\n",
        "\t<font ref=\"-999\" kind=\"StyleItem\"/>\r\n",
        "\t<text>Сохранить &amp; spacing</text>\r\n</document>\r\n"
    );
    let expected = input
        .replace("style:TitleLevel2", "-59")
        .replace("style:TitleLevel3", "-50")
        .replace("style:TitleLevel4", "-51")
        .replace("style:TitleLevel5", "-52")
        .replace("style:TextLevel1", "-53")
        .replace("style:TextLevel2", "-54")
        .replace("style:TextLevel3", "-55")
        .replace("style:SubtitleLevel1", "-56");
    assert_eq!(
        with_v85_style_fonts_by_code(input.to_owned(), &BTreeMap::new()).as_bytes(),
        expected.as_bytes()
    );
    let refs = BTreeMap::from([("custom-uuid".to_owned(), "StyleItem.TitleLevel4".to_owned())]);
    assert_eq!(
        with_v85_style_fonts_by_code(input.to_owned(), &refs),
        expected.replace("ref=\"-51\"", "ref=\"style:TitleLevel4\"")
    );
}
