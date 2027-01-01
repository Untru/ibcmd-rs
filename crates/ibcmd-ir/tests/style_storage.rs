use base64::Engine;
use flate2::read::DeflateDecoder;
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::{
    brace_codec::{
        decode_palette_color_row, decode_style_item_row, encode_palette_color_row,
        encode_style_item_row,
    },
    edt_codec::encode_edt_mdo_with_resolver,
    ir::{MapResolver, RefResolver},
    xml_codec::{decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver},
};
use ibcmd_restructure::brace::parse_row;
use ibcmd_v8::reader::StreamingReader;
use std::{
    io::{Cursor, Read},
    path::Path,
};

struct NoLookup;
impl RefResolver for NoLookup {
    fn name_of(&self, _: &str) -> Option<&str> {
        panic!("unexpected UUID lookup")
    }
    fn uuid_of(&self, _: &str) -> Option<&str> {
        panic!("unexpected name lookup")
    }
}

#[test]
fn unknown_codes_and_malformed_references_are_not_guessed() {
    use ibcmd_ir::style_codec::{decode_color_brace, decode_font_brace};
    for text in [
        "{3,3,{2147483647}}",
        "{3,3,{0,bad}}",
        "{3,4,{1}}",
        "{3,4,{0,0}}",
        "{4,4,{0},4}",
        "{4,4,{255},5}",
        "{4,4,{0,1},5}",
        "{4,3,{1},5}",
    ] {
        assert!(
            decode_color_brace(&parse_row(text.as_bytes()).unwrap(), &NoLookup, "color").is_err(),
            "{text}"
        );
    }
    for text in ["{7,2,0,{2147483647},1,100}", "{7,2,0,{0,bad},1,100}"] {
        assert!(
            decode_font_brace(&parse_row(text.as_bytes()).unwrap(), &NoLookup, "font").is_err(),
            "{text}"
        );
    }
}

#[test]
fn style_item_auto_round_trips_through_designer() -> anyhow::Result<()> {
    let profile = ProfileId::V8_3_27;
    let stored = concat!(
        r##"{1,{3,0,{"#",9cd510c7-abfc-11d4-9434-004095e12fc7,2,{3,4,{0}}},"##,
        r#"{3,{1,0,11111111-1111-4111-8111-111111111111},"Example",{0},"",0,0,00000000-0000-0000-0000-000000000000,0}},0}"#,
    );
    let row = parse_row(stored.as_bytes())?;
    let object = decode_style_item_row(&row, profile, &NoLookup)?;
    let xml = encode_metadata_xml_with_resolver(&object, profile, &NoLookup)?;
    assert!(xml.contains(r#"<Value xsi:type="v8ui:Color">auto</Value>"#));
    let restored = decode_metadata_xml_with_resolver(
        xml.as_bytes(),
        ObjectKind::StyleItem,
        profile,
        true,
        &NoLookup,
    )?;
    assert_eq!(encode_style_item_row(&restored, profile, &NoLookup)?, row);
    Ok(())
}

#[test]
fn automatic_style_color_keeps_revision_specific_encoding() -> anyhow::Result<()> {
    use ibcmd_ir::style_codec::{
        decode_color_brace, decode_color_designer, encode_color_brace, encode_color_designer,
    };
    let label = "StyleItem.Value";
    let auto = decode_color_designer("auto", label)?;
    for (profile, text) in [
        (ProfileId::V8_3_27, "{3,4,{0}}"),
        (ProfileId::V8_5_1, "{4,4,{-1},4}"),
    ] {
        let row = parse_row(text.as_bytes())?;
        let color = decode_color_brace(&row, &NoLookup, label)?;
        assert_eq!(encode_color_designer(&color, &NoLookup)?, "auto");
        assert_eq!(encode_color_brace(&auto, profile, &NoLookup, label)?, row);
    }
    let row = parse_row(b"{3,4,{-1}}")?;
    let color = decode_color_brace(&row, &NoLookup, label)?;
    assert_eq!(encode_color_designer(&color, &NoLookup)?, "auto");
    assert_eq!(
        encode_color_brace(&color, ProfileId::V8_3_27, &NoLookup, label)?,
        row
    );
    Ok(())
}

#[test]
fn combined_styles_keep_wire_identity_and_project_like_native_xml() -> anyhow::Result<()> {
    for (platform, profile) in [
        ("8.3.27.2214", ProfileId::V8_3_27),
        ("8.5.1.1529", ProfileId::V8_5_1),
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(platform)
            .join("combined");
        let text = std::fs::read_to_string(root.join("configuration.cf.b64"))?;
        let data = base64::engine::general_purpose::STANDARD
            .decode(text.split_whitespace().collect::<String>())?;
        let mut reader = StreamingReader::open_default(Cursor::new(data))?;
        let empty = NoLookup;
        let mut names = MapResolver::default();
        let mut rows = Vec::new();
        for (kind, folder) in [
            (ObjectKind::StyleItem, "StyleItems"),
            (ObjectKind::PaletteColor, "PaletteColors"),
        ] {
            if kind == ObjectKind::PaletteColor && profile == ProfileId::V8_3_27 {
                continue;
            }
            let start = rows.len();
            for entry in std::fs::read_dir(root.join("native").join(folder))? {
                let path = entry?.path();
                if path.extension().and_then(|e| e.to_str()) != Some("xml") {
                    continue;
                }
                let xml = std::fs::read_to_string(&path)?;
                let from_xml =
                    decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &names)?;
                let packed = reader.read_named_data(&from_xml.uuid)?.unwrap();
                let mut raw = Vec::new();
                DeflateDecoder::new(&packed[..]).read_to_end(&mut raw)?;
                let row = parse_row(&raw)?;
                if kind == ObjectKind::StyleItem {
                    names.insert(
                        format!("StyleItem.{}", path.file_stem().unwrap().to_str().unwrap()),
                        &from_xml.uuid,
                    );
                }
                let decode = |row: &ibcmd_restructure::brace::Brace| {
                    if kind == ObjectKind::StyleItem {
                        decode_style_item_row(row, profile, &empty)
                    } else {
                        decode_palette_color_row(row, profile, &empty)
                    }
                };
                let object = decode(&row)?;
                let back = if kind == ObjectKind::StyleItem {
                    encode_style_item_row(&object, profile, &empty)?
                } else {
                    encode_palette_color_row(&object, profile, &empty)?
                };
                assert_eq!(row, back, "{}", path.display());
                assert_eq!(decode(&back)?, object);
                rows.push((object, from_xml, xml));
            }
            assert!(rows.len() > start);
            eprintln!("{platform}/{kind:?}: {} rows", rows.len() - start);
        }
        for (object, from_xml, xml) in rows {
            assert_eq!(
                encode_metadata_xml_with_resolver(&object, profile, &names)?,
                xml
            );
            assert_eq!(
                encode_edt_mdo_with_resolver(&object, profile, &names)?,
                encode_edt_mdo_with_resolver(&from_xml, profile, &names)?
            );
        }
    }
    Ok(())
}
