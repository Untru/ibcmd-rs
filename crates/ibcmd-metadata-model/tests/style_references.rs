use ibcmd_format_schema::{ProfileId, palette_color, style_item};
use ibcmd_ir::{
    brace_codec::{
        decode_palette_color_row, decode_style_item_row, encode_palette_color_row,
        encode_style_item_row,
    },
    edt_codec::encode_edt_mdo_with_resolver,
    ir::MapResolver,
    xml_codec::encode_metadata_xml_with_resolver,
};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row,
    command_references::ReferenceCode,
    export::{DeferredDescriptor, ExportContext, NameIndex, StyleDescriptor},
    objects::parts::Compat,
};

#[test]
fn stored_references_require_top_level_styles_and_follow_renames() -> anyhow::Result<()> {
    let owner = "11111111-2222-4333-8444-555555555555";
    let target = "11111111-2222-4333-8444-6666666666AA";
    let header = format!(
        r#"{{3,{{1,0,{owner}}},"Example",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
    );
    for (kind, raw, builtin, field) in [
        (
            "StyleItem",
            format!(
                r##"{{1,{{3,0,{{"#",{},2,{{3,3,{{0,{target}}}}}}},{header}}},0}}"##,
                style_item::COLOR_TYPE_UUID
            ),
            "FormBackColor",
            style_item::F_VALUE,
        ),
        (
            "StyleItem",
            format!(
                r##"{{1,{{3,1,{{"#",{},1,{{7,2,0,{{0,{target}}},1,100}},0}},{header}}},0}}"##,
                style_item::FONT_TYPE_UUID
            ),
            "NormalTextFont",
            style_item::F_VALUE,
        ),
        (
            "PaletteColor",
            format!("{{1,{{0,{header},{{4,3,{{0,{target}}},3}}}},0}}"),
            "FormBackColor",
            palette_color::F_COLOR,
        ),
    ] {
        let row = parse_row(raw.as_bytes())?;
        let palette = kind == "PaletteColor";
        let profile = if palette {
            ProfileId::V8_5_1
        } else {
            ProfileId::V8_3_27
        };
        let version = profile.xml_version();
        let empty = MapResolver::default();
        let object = if palette {
            decode_palette_color_row(&row, profile, &empty)?
        } else {
            decode_style_item_row(&row, profile, &empty)?
        };
        assert!(DeferredDescriptor::prepare(kind, &row, version).is_none());
        for (invalid, code) in [
            (None, ReferenceCode::MissingTarget),
            (Some("Catalog.Other"), ReferenceCode::WrongKind),
            (Some("StyleItem.Parent.Child.A"), ReferenceCode::WrongKind),
        ] {
            let mut index = NameIndex::default();
            let mut resolver = MapResolver::default();
            if let Some(name) = invalid {
                index.insert_name(&target.to_ascii_lowercase(), name);
                resolver.insert(name, target);
            }
            let (_, style) = StyleDescriptor::prepare(kind, &row, version)?;
            let errors = style.diagnostics(&index, 17);
            assert_eq!(errors.len(), 1);
            let d = &errors[0];
            assert_eq!(
                (
                    d.row,
                    d.field,
                    d.owner.as_str(),
                    d.target.as_str(),
                    d.expected,
                    d.code
                ),
                (17, field, owner, target, "StyleItem", code)
            );
            assert!(encode_metadata_xml_with_resolver(&object, profile, &resolver).is_err());
            assert!(encode_edt_mdo_with_resolver(&object, profile, &resolver).is_err());
        }
        let mut resolver = MapResolver::default();
        for name in ["Old", builtin] {
            let full = format!("StyleItem.{name}");
            let mut names = NameIndex::default();
            names.insert_name(&target.to_ascii_lowercase(), &full);
            resolver.insert(full, target);
            let (_, style) = StyleDescriptor::prepare(kind, &row, version)?;
            assert!(style.diagnostics(&names, 17).is_empty());
            let xml = style.into_xml(&ExportContext {
                names,
                version: version.to_owned(),
                compat: Compat(8, 3, 27),
            })?;
            assert!(xml.contains(&format!("style:{name}")));
            assert!(
                encode_edt_mdo_with_resolver(&object, profile, &resolver)?
                    .contains(&format!("Style.{name}"))
            );
            let back = if palette {
                encode_palette_color_row(&object, profile, &resolver)?
            } else {
                encode_style_item_row(&object, profile, &resolver)?
            };
            assert_eq!(row, back);
        }
    }
    Ok(())
}
