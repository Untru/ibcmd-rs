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
        "{4,4,{1},4}",
        "{4,4,{0,0},4}",
        "{4,4,{0},3}",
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
fn packed_fonts_require_known_bits_and_exact_scale_tails() -> anyhow::Result<()> {
    use ibcmd_ir::style_codec::{decode_font_brace, encode_font_brace};

    for (rev, profile) in [(7, ProfileId::V8_3_27), (8, ProfileId::V8_5_1)] {
        for (kind, slot) in [(1, "{0},"), (2, "{-20},"), (3, "")] {
            let row = |mask: i64, tail: &str| {
                parse_row(format!("{{{rev},{kind},{mask},{slot}{tail}}}").as_bytes())
            };
            for (mask, tail) in [
                (0, "1,100"),
                (512, "1,120"),
                (575, r#"100,700,1,0,1,"Example",1,100"#),
            ] {
                let input = row(mask, tail)?;
                let font = decode_font_brace(&input, &NoLookup, "font")?;
                assert_eq!(encode_font_brace(&font, profile, &NoLookup, "font")?, input);
            }
            for (mask, tail) in [
                (64, "1,100"),
                (128, "1,100"),
                (256, "1,100"),
                (256, "1,100,0"),
                (1024, "1,100"),
                (0, "1"),
                (0, "1,120"),
                (0, "1,100,0"),
                (512, "1,120,0"),
                (512, "0,120"),
            ] {
                let bad = row(mask, tail)?;
                assert!(
                    decode_font_brace(&bad, &NoLookup, "font").is_err(),
                    "{bad:?}"
                );
            }
        }
    }
    Ok(())
}

fn sample_header(profile: ProfileId) -> &'static str {
    match profile {
        ProfileId::V8_3_27 | ProfileId::V8_5_1 => {
            r#"{3,{1,0,11111111-1111-4111-8111-111111111111},"Example",{0},"",0,0,00000000-0000-0000-0000-000000000000,0}"#
        }
        ProfileId::V8_5_4 => {
            r#"{4,{1,0,11111111-1111-4111-8111-111111111111},"Example",{0},"",0,0,00000000-0000-0000-0000-000000000000,0,0,3}"#
        }
    }
}

#[test]
fn style_item_auto_round_trips_through_designer() -> anyhow::Result<()> {
    for (profile, color) in [
        (ProfileId::V8_3_27, "{3,4,{0}}"),
        (ProfileId::V8_5_1, "{4,4,{0},4}"),
        (ProfileId::V8_5_4, "{4,4,{0},4}"),
    ] {
        let header = sample_header(profile);
        let value = format!(r##"{{"#",9cd510c7-abfc-11d4-9434-004095e12fc7,2,{color}}}"##);
        let row = parse_row(format!("{{1,{{3,0,{value},{header}}},0}}").as_bytes())?;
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
    }
    Ok(())
}

#[test]
fn automatic_palette_color_is_distinct_from_palette_index_zero() -> anyhow::Result<()> {
    for profile in [ProfileId::V8_5_1, ProfileId::V8_5_4] {
        let header = sample_header(profile);
        for (color, expected) in [("{4,4,{0},4}", "auto"), ("{4,4,{0},5}", "pal:FirstBrand")] {
            let row = parse_row(format!("{{1,{{0,{header},{color}}},0}}").as_bytes())?;
            let object = decode_palette_color_row(&row, profile, &NoLookup)?;
            let xml = encode_metadata_xml_with_resolver(&object, profile, &NoLookup)?;
            assert!(xml.contains(&format!("<Color>{expected}</Color>")));
            let restored = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                ObjectKind::PaletteColor,
                profile,
                true,
                &NoLookup,
            )?;
            let back = encode_palette_color_row(&restored, profile, &NoLookup)?;
            assert_eq!(back, row);
        }
    }
    Ok(())
}

#[test]
fn automatic_style_color_preserves_stored_minus_one() -> anyhow::Result<()> {
    use ibcmd_ir::style_codec::{decode_color_brace, encode_color_brace, encode_color_designer};
    let label = "StyleItem.Value";
    for (profile, text) in [
        (ProfileId::V8_3_27, "{3,4,{-1}}"),
        (ProfileId::V8_5_1, "{4,4,{-1},4}"),
        (ProfileId::V8_5_4, "{4,4,{-1},4}"),
    ] {
        let row = parse_row(text.as_bytes())?;
        let color = decode_color_brace(&row, &NoLookup, label)?;
        assert_eq!(encode_color_designer(&color, &NoLookup)?, "auto");
        assert_eq!(encode_color_brace(&color, profile, &NoLookup, label)?, row);
    }
    Ok(())
}

#[test]
fn revision_eight_absolute_font_exports_all_explicit_fields() -> anyhow::Result<()> {
    use ibcmd_ir::style_codec::decode_font_brace;

    let font = r#"{8,0,831,100,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1,100,0}"#;
    for profile in [ProfileId::V8_5_1, ProfileId::V8_5_4] {
        let header = sample_header(profile);
        let value = format!(r##"{{"#",9cd510c8-abfc-11d4-9434-004095e12fc7,1,{font},0}}"##);
        let row = parse_row(format!("{{1,{{3,1,{value},{header}}},0}}").as_bytes())?;
        let object = decode_style_item_row(&row, profile, &NoLookup)?;
        let xml = encode_metadata_xml_with_resolver(&object, profile, &NoLookup)?;
        assert!(xml.contains(concat!(
            r#"<Value xsi:type="v8ui:Font" faceName="Arial" height="10" bold="false" "#,
            r#"italic="false" underline="false" strikeout="false" kind="Absolute" scale="100"/>"#,
        )));
        assert_eq!(encode_style_item_row(&object, profile, &NoLookup)?, row);
        let import = |source: &str, target| {
            decode_metadata_xml_with_resolver(
                source.as_bytes(),
                ObjectKind::StyleItem,
                target,
                true,
                &NoLookup,
            )
        };
        let source = xml.replace(r#"scale="100""#, r#"scale="100" lineHeight="0""#);
        let explicit = import(&source, profile)?;
        assert_eq!(encode_style_item_row(&explicit, profile, &NoLookup)?, row);
        assert_eq!(
            encode_metadata_xml_with_resolver(&explicit, profile, &NoLookup)?,
            xml
        );
        for bad in [
            source.replace(r#"lineHeight="0""#, r#"lineHeight="1""#),
            source.replace(r#"kind="Absolute""#, r#"kind="AutoFont""#),
        ] {
            let err = import(&bad, profile).unwrap_err();
            assert!(err.to_string().contains("lineHeight"));
        }
        let legacy = source.replace("2.21", "2.20").replace("2.22", "2.20");
        let err = import(&legacy, ProfileId::V8_3_27).unwrap_err();
        assert!(err.to_string().contains("lineHeight"));

        let restored = import(&xml, profile)?;
        let canonical = encode_style_item_row(&restored, profile, &NoLookup)?;
        let omitted = value.replace(",831,", ",575,");
        let expected = parse_row(format!("{{1,{{3,1,{omitted},{header}}},0}}").as_bytes())?;
        assert_eq!(canonical, expected);
        let decoded = decode_style_item_row(&canonical, profile, &NoLookup)?;
        let again = encode_metadata_xml_with_resolver(&decoded, profile, &NoLookup)?;
        assert_eq!(again, xml);
    }

    let row = parse_row(font.as_bytes())?;
    for index in [0, 2, 4, 5, 6, 11, 12, 13, 14, 15, 17, 19] {
        let mut bad = row.clone();
        bad.as_list_mut().unwrap()[index] = ibcmd_restructure::brace::Brace::num(9);
        assert!(decode_font_brace(&bad, &NoLookup, "font").is_err());
    }
    for bad in [
        font.replacen("{8,", "{7,", 1),
        font.replace("100,0}", "100}"),
        font.replace("100,0}", "100,0,0}"),
    ] {
        assert!(decode_font_brace(&parse_row(bad.as_bytes())?, &NoLookup, "font").is_err());
    }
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
