//! Clean-room regression and round-trip tests for the 7 simple flat `MdObject`
//! metadata classes migrated onto unified `ClassSchema` + `ibcmd-ir` (#1347):
//! - `Language`
//! - `Role`
//! - `CommonPicture` (declarative rev 3 and rev 4)
//! - `CommonTemplate` (rev 4 and 8.5.4 rev 5, all 10 `TemplateType` values)
//! - `StyleItem` (V0–V3 headers, Color/Font/Border, 8.3.27 vs 8.5.1+ `pal:`)
//! - `PaletteColor` (8.5.1+ / XML 2.21+)
//! - `Interface` (inverted `Switchable`, multiline CRLF, fail-closed checks)

use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema, common_picture as cp, common_template as ct,
    interface as iface, language as lang, md_object as md, palette_color as pc, role,
    style_item as si,
};
use ibcmd_ir::brace_codec::{
    decode_common_picture_row, decode_common_template_row, decode_interface_row,
    decode_language_row, decode_palette_color_row, decode_role_row, decode_style_item_row,
    encode_common_picture_row, encode_common_template_row, encode_interface_row,
    encode_language_row, encode_palette_color_row, encode_role_row, encode_style_item_row,
};
use ibcmd_ir::edt_codec::{
    decode_edt_inline_entity, decode_edt_mdo_with_resolver, encode_edt_inline_entity_with_eol,
    encode_edt_mdo_to, encode_edt_mdo_with_resolver,
};
use ibcmd_ir::ir::{
    BorderIr, ColorIr, FontIr, FontKindIr, IrObject, IrValue, MapResolver, StyleValueIr,
};
use ibcmd_ir::xml_codec::{
    decode_metadata_xml_with_resolver, encode_metadata_xml_to, encode_metadata_xml_with_resolver,
};
use ibcmd_restructure::brace::{Brace, parse_row};

const U1: &str = "11111111-1111-4111-8111-111111111111";
const U2: &str = "22222222-2222-4222-8222-222222222222";
const U3: &str = "33333333-3333-4333-8333-333333333333";
const P1: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const NIL: &str = "00000000-0000-0000-0000-000000000000";

fn parse(text: &str) -> Brace {
    parse_row(text.as_bytes()).expect("valid brace literal")
}

fn historical_headers(uuid: &str, name: &str) -> [String; 4] {
    [
        format!("{{0,{{0,0,{uuid}}},\"{name}\",{{0}},\"\"}}"),
        format!("{{1,{{0,0,{uuid}}},\"{name}\",{{0}},\"\",0,1,{P1},3}}"),
        format!("{{2,{{1,0,{uuid}}},\"{name}\",{{0}},\"\",0,0,{NIL}}}"),
        format!("{{3,{{1,0,{uuid}}},\"{name}\",{{0}},\"\",0,0,{NIL},0}}"),
    ]
}

fn canonical_header(uuid: &str, name: &str) -> String {
    format!("{{3,{{1,0,{uuid}}},\"{name}\",{{0}},\"\",0,0,{NIL},0}}")
}

fn assert_edt_fields_match(actual: &IrObject, expected: &IrObject) {
    let mut fields = actual.fields.clone();
    assert_eq!(
        fields.remove(&md::F_OBJECT_BELONGING),
        Some(IrValue::Str("Native".to_owned()))
    );
    assert_eq!(fields, expected.fields);
}

// ---------------------------------------------------------------------------
// 1. ClassSchema inheritance & @MdProperty UUIDs
// ---------------------------------------------------------------------------

#[test]
fn all_seven_classes_inherit_md_object_and_resolve_property_ids() {
    use md::{MdClass, class_schema};

    for (class, expected_parents) in [
        (MdClass::Language, &[MdClass::MdObject][..]),
        (MdClass::Role, &[MdClass::MdObject][..]),
        (MdClass::CommonPicture, &[MdClass::MdObject][..]),
        (MdClass::BasicTemplate, &[MdClass::MdObject][..]),
        (MdClass::CommonTemplate, &[MdClass::BasicTemplate][..]),
        (MdClass::StyleItem, &[MdClass::MdObject][..]),
        (MdClass::PaletteColor, &[MdClass::MdObject][..]),
        (MdClass::Interface, &[MdClass::MdObject][..]),
    ] {
        let cs = class_schema(class).expect("class schema registered");
        assert_eq!(
            cs.parents, expected_parents,
            "parents mismatch for {class:?}"
        );
    }

    let checks = [
        (
            ObjectKind::Language,
            ProfileId::V8_3_27,
            "4B2A2BCF-A845-41BA-A03D-05B09A2C6C11",
            lang::F_LANGUAGE_CODE,
        ),
        (
            ObjectKind::CommonPicture,
            ProfileId::V8_3_27,
            "475defa1-3251-4561-b313-24639a93ed63",
            cp::F_AVAILABILITY_FOR_CHOICE,
        ),
        (
            ObjectKind::CommonPicture,
            ProfileId::V8_3_27,
            "02f3f4dd-36ab-4fd0-a714-1f48d478e678",
            cp::F_AVAILABILITY_FOR_APPEARANCE,
        ),
        (
            ObjectKind::CommonTemplate,
            ProfileId::V8_3_27,
            "84bb2ea5-9bcf-47e8-9d48-1b72249944a9",
            ct::F_TEMPLATE_TYPE,
        ),
        (
            ObjectKind::StyleItem,
            ProfileId::V8_3_27,
            "1ab4ba03-e4e6-4bf0-93e9-fcc28cc67567",
            si::F_TYPE,
        ),
        (
            ObjectKind::StyleItem,
            ProfileId::V8_3_27,
            "36e0f718-e0ba-4369-af8b-aff9a4ad7a35",
            si::F_VALUE,
        ),
        (
            ObjectKind::PaletteColor,
            ProfileId::V8_5_1,
            "5b5f30c1-e15a-4dc1-a417-396952425286",
            pc::F_COLOR,
        ),
        (
            ObjectKind::Interface,
            ProfileId::V8_3_27,
            "294048e0-d1f1-11d5-a3c1-0050bae0a776",
            iface::F_SWITCHABLE,
        ),
    ];

    for (kind, profile, property_id, expected_field) in checks {
        let schema = ResolvedSchema::resolve_cached(kind, profile);
        assert_eq!(
            schema.field_by_property_id(property_id).map(|f| f.id),
            Some(expected_field),
            "own @MdProperty lookup failed for {kind:?} {property_id}"
        );
        assert_eq!(
            schema
                .field_by_property_id("cf4abea2-37b2-11d4-940f-008048da11f9")
                .map(|f| f.id),
            Some(md::F_NAME),
            "inherited MdObject.name lookup failed for {kind:?}"
        );
    }

    // Role has no own non-transient properties; verify transient `rights` UUID.
    let role_cs = class_schema(MdClass::Role).unwrap();
    assert!(
        role_cs.transient.iter().any(|t| t.edt_tag == "rights"
            && t.property_id == Some("3245b9fe-57f9-43dc-9c11-030f0617ce16"))
    );
    let role_schema = ResolvedSchema::resolve_cached(ObjectKind::Role, ProfileId::V8_3_27);
    assert_eq!(
        role_schema
            .field_by_property_id("cf4abea2-37b2-11d4-940f-008048da11f9")
            .map(|f| f.id),
        Some(md::F_NAME)
    );
}

// ---------------------------------------------------------------------------
// 2. Language
// ---------------------------------------------------------------------------

#[test]
fn language_round_trips_brace_xml_and_inline_edt() {
    let resolver = MapResolver::default();
    let mut obj = IrObject::new(ObjectKind::Language, U1);
    obj.set(md::F_NAME, IrValue::Str("SampleEnglish".to_owned()));
    obj.set(
        md::F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Sample English".to_owned())]),
    );
    obj.set(md::F_COMMENT, IrValue::Str("Test language".to_owned()));
    obj.set(lang::F_LANGUAGE_CODE, IrValue::Str("en".to_owned()));

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let row = encode_language_row(&obj, profile, &resolver).unwrap();
        let from_row = decode_language_row(&row, profile, &resolver).unwrap();
        assert_eq!(from_row.uuid, U1);
        assert_eq!(from_row.fields, obj.fields);

        let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
        assert!(xml.contains("<LanguageCode>en</LanguageCode>"));
        let from_xml = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::Language,
            profile,
            true,
            &resolver,
        )
        .unwrap();
        assert_eq!(from_xml.fields, obj.fields);

        // `Language` is serialized inline inside `Configuration.mdo` in EDT.
        let inline =
            encode_edt_inline_entity_with_eol(&obj, profile, "languages", "  ", "\r\n").unwrap();
        assert!(inline.contains("<languageCode>en</languageCode>"));
        let from_inline =
            decode_edt_inline_entity(inline.as_bytes(), ObjectKind::Language, profile).unwrap();
        assert_edt_fields_match(&from_inline, &obj);
    }

    // Historical V0–V3 headers decode and normalize to canonical V3.
    for header in historical_headers(U1, "SampleLang") {
        let raw = parse(&format!("{{1,{{0,{header},\"en\"}},0}}"));
        let decoded = decode_language_row(&raw, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            decoded.get(lang::F_LANGUAGE_CODE),
            Some(&IrValue::Str("en".to_owned()))
        );
        let reencoded = encode_language_row(&decoded, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            reencoded,
            parse(&format!(
                "{{1,{{0,{},\"en\"}},0}}",
                canonical_header(U1, "SampleLang")
            ))
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Role
// ---------------------------------------------------------------------------

#[test]
fn role_round_trips_and_accepts_alternate_trailing_flag() {
    let resolver = MapResolver::default();
    let mut obj = IrObject::new(ObjectKind::Role, U1);
    obj.set(md::F_NAME, IrValue::Str("SampleReader".to_owned()));
    obj.set(
        md::F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Sample reader".to_owned())]),
    );
    obj.set(md::F_COMMENT, IrValue::Str(String::new()));

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4] {
        let row = encode_role_row(&obj, profile, &resolver).unwrap();
        assert_eq!(row.at(&[1, 2]).and_then(|n| n.as_atom()), Some("1"));
        assert_eq!(row.at(&[1, 3]).and_then(|n| n.as_atom()), Some("0"));
        assert_eq!(row.at(&[1, 4]).and_then(|n| n.as_atom()), Some("0"));
        let from_row = decode_role_row(&row, profile, &resolver).unwrap();
        assert_eq!(from_row.fields, obj.fields);

        let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
        assert!(xml.contains("<Role uuid="));
        let from_xml = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::Role,
            profile,
            true,
            &resolver,
        )
        .unwrap();
        assert_eq!(from_xml.fields, obj.fields);

        let mdo = encode_edt_mdo_with_resolver(&obj, profile, &resolver).unwrap();
        assert!(mdo.contains("mdclass:Role"));
        assert!(!mdo.contains("rights"));
        let from_mdo =
            decode_edt_mdo_with_resolver(mdo.as_bytes(), ObjectKind::Role, profile, &resolver)
                .unwrap();
        assert_edt_fields_match(&from_mdo, &obj);
    }

    // Revision 6 is unchanged across profiles; all three trailing booleans
    // are accepted for any rev-6 header and preserved on re-encode.
    for tail in ["1,0,0", "1,0,1", "0,0,0", "0,0,1", "1,1,1"] {
        for header in historical_headers(U1, "SampleRole") {
            let raw = parse(&format!("{{1,{{6,{header},{tail}}},0}}"));
            let decoded = decode_role_row(&raw, ProfileId::V8_3_27, &resolver).unwrap();
            assert_eq!(
                decoded.get(role::F_NAME),
                Some(&IrValue::Str("SampleRole".to_owned()))
            );
            let reencoded = encode_role_row(&decoded, ProfileId::V8_3_27, &resolver).unwrap();
            assert_eq!(
                reencoded,
                parse(&format!(
                    "{{1,{{6,{},{tail}}},0}}",
                    canonical_header(U1, "SampleRole")
                ))
            );
        }
    }
    // The 8.5.4 extension sample stores a V4 header with `0,0,0` on Role
    // revision 6; the same codec accepts it and preserves the flags.
    let extension_role = parse(&format!(
        "{{1,{{6,{{4,{{1,0,{U1}}},\"SampleRole\",{{0}},\"\",0,0,{NIL},0,0,3}},0,0,0}},0}}"
    ));
    let decoded = decode_role_row(&extension_role, ProfileId::V8_5_4, &resolver).unwrap();
    assert_eq!(
        encode_role_row(&decoded, ProfileId::V8_5_4, &resolver).unwrap(),
        extension_role
    );
    // Non-boolean trailing values fail closed.
    let invalid = parse(&format!(
        "{{1,{{6,{},2,0,0}},0}}",
        canonical_header(U1, "SampleRole")
    ));
    assert!(decode_role_row(&invalid, ProfileId::V8_5_4, &resolver).is_err());
}

// ---------------------------------------------------------------------------
// 4. CommonPicture (declarative rev 3 and rev 4)
// ---------------------------------------------------------------------------

#[test]
fn common_picture_handles_declarative_rev3_and_rev4_without_text_rewrite() {
    let resolver = MapResolver::default();

    // Historical rev 3 `{1, {3, <header>}, 0}` with V0–V3 headers decodes with
    // both flags false and writes canonical rev 4 `{1, {4, <V3>, 0, 0}, 0}`.
    for header in historical_headers(U1, "LegacyIcon") {
        let rev3 = parse(&format!("{{1,{{3,{header}}},0}}"));
        let decoded = decode_common_picture_row(&rev3, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            decoded.get(cp::F_AVAILABILITY_FOR_CHOICE),
            Some(&IrValue::Bool(false))
        );
        assert_eq!(
            decoded.get(cp::F_AVAILABILITY_FOR_APPEARANCE),
            Some(&IrValue::Bool(false))
        );
        let reencoded = encode_common_picture_row(&decoded, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            reencoded,
            parse(&format!(
                "{{1,{{4,{},0,0}},0}}",
                canonical_header(U1, "LegacyIcon")
            ))
        );
    }

    // All 4 flag combinations round-trip through Brace, Designer XML 2.20/2.21, and EDT.
    for (choice, appearance) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut obj = IrObject::new(ObjectKind::CommonPicture, U1);
        obj.set(md::F_NAME, IrValue::Str("SampleIcon".to_owned()));
        obj.set(md::F_SYNONYM, IrValue::Localized(vec![]));
        obj.set(md::F_COMMENT, IrValue::Str(String::new()));
        obj.set(cp::F_AVAILABILITY_FOR_CHOICE, IrValue::Bool(choice));
        obj.set(cp::F_AVAILABILITY_FOR_APPEARANCE, IrValue::Bool(appearance));

        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let row = encode_common_picture_row(&obj, profile, &resolver).unwrap();
            let from_row = decode_common_picture_row(&row, profile, &resolver).unwrap();
            assert_eq!(from_row.fields, obj.fields);

            let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
            let from_xml = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                ObjectKind::CommonPicture,
                profile,
                true,
                &resolver,
            )
            .unwrap();
            assert_eq!(from_xml.fields, obj.fields);

            let mdo = encode_edt_mdo_with_resolver(&obj, profile, &resolver).unwrap();
            let from_mdo = decode_edt_mdo_with_resolver(
                mdo.as_bytes(),
                ObjectKind::CommonPicture,
                profile,
                &resolver,
            )
            .unwrap();
            assert_edt_fields_match(&from_mdo, &obj);
        }
    }
}

// ---------------------------------------------------------------------------
// 5. CommonTemplate (rev 4 & 8.5.4 rev 5, all 10 TemplateType values)
// ---------------------------------------------------------------------------

#[test]
fn common_template_round_trips_all_types_and_revisions() {
    let resolver = MapResolver::default();
    let types = [
        ("SpreadsheetDocument", 0),
        ("BinaryData", 1),
        ("ActiveDocument", 2),
        ("HTMLDocument", 3),
        ("TextDocument", 4),
        ("GeographicalSchema", 5),
        ("DataCompositionSchema", 6),
        ("DataCompositionAppearanceTemplate", 7),
        ("GraphicalSchema", 8),
        ("AddIn", 9),
    ];

    for (type_name, code) in types {
        let mut obj = IrObject::new(ObjectKind::CommonTemplate, U1);
        obj.set(md::F_NAME, IrValue::Str(format!("Sample{type_name}")));
        obj.set(md::F_SYNONYM, IrValue::Localized(vec![]));
        obj.set(md::F_COMMENT, IrValue::Str(String::new()));
        obj.set(
            ct::F_TEMPLATE_TYPE,
            IrValue::Enum(Some(type_name.to_owned())),
        );

        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4] {
            let row = encode_common_template_row(&obj, profile, &resolver).unwrap();
            let expected = if profile == ProfileId::V8_5_4 {
                format!(
                    "{{1,{{5,{{4,{{1,0,{U1}}},\"Sample{type_name}\",{{0}},\"\",0,0,{NIL},0,0,3}},{code},1}},0}}"
                )
            } else {
                format!(
                    "{{1,{{4,{},{code}}},0}}",
                    canonical_header(U1, &format!("Sample{type_name}"))
                )
            };
            assert_eq!(row, parse(&expected));

            let from_row = decode_common_template_row(&row, profile, &resolver).unwrap();
            let mut expected_fields = obj.fields.clone();
            if profile == ProfileId::V8_5_4 {
                expected_fields.insert(
                    ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR,
                    IrValue::Enum(Some("Warning".to_owned())),
                );
            }
            assert_eq!(from_row.fields, expected_fields);

            // Also verify 8.5.4 rev 5 `{1, {5, <V4 header>, code, 1}, 0}` decodes identically.
            let rev5_v4 = parse(&format!(
                "{{1,{{5,{{4,{{1,0,{U1}}},\"Sample{type_name}\",{{0}},\"\",0,0,{NIL},0,0,3}},{code},1}},0}}"
            ));
            let from_rev5 = decode_common_template_row(&rev5_v4, profile, &resolver).unwrap();
            if profile == ProfileId::V8_5_4 {
                assert_eq!(from_rev5.fields, expected_fields);
            } else {
                assert_eq!(from_rev5.fields, obj.fields);
            }

            let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
            assert!(xml.contains(&format!("<TemplateType>{type_name}</TemplateType>")));
            let from_xml = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                ObjectKind::CommonTemplate,
                profile,
                true,
                &resolver,
            )
            .unwrap();
            assert_eq!(from_xml.fields, obj.fields);

            let mdo = encode_edt_mdo_with_resolver(&obj, profile, &resolver).unwrap();
            let from_mdo = decode_edt_mdo_with_resolver(
                mdo.as_bytes(),
                ObjectKind::CommonTemplate,
                profile,
                &resolver,
            )
            .unwrap();
            assert_edt_fields_match(&from_mdo, &obj);
        }
    }

    // Historical V0–V3 headers decode cleanly.
    for header in historical_headers(U1, "LegacyTpl") {
        let raw = parse(&format!("{{1,{{4,{header},4}},0}}"));
        let decoded = decode_common_template_row(&raw, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            decoded.get(ct::F_TEMPLATE_TYPE),
            Some(&IrValue::Enum(Some("TextDocument".to_owned())))
        );
    }
}

// ---------------------------------------------------------------------------
// 6. StyleItem (V0–V3 headers, Color/Font/Border, 8.3.27 vs 8.5.1+ pal:)
// ---------------------------------------------------------------------------

#[test]
fn style_item_round_trips_colors_fonts_borders_and_headers() {
    let mut resolver = MapResolver::default();
    resolver.insert("StyleItem.CustomBaseColor", U2);
    resolver.insert("StyleItem.CustomBaseFont", U3);

    let cases = [
        (
            "Color",
            StyleValueIr::Color(ColorIr::Rgb {
                r: 0xFF,
                g: 0xEC,
                b: 0x9D,
            }),
            ProfileId::V8_3_27,
        ),
        (
            "Color",
            StyleValueIr::Color(ColorIr::Auto),
            ProfileId::V8_3_27,
        ),
        (
            "Color",
            StyleValueIr::Color(ColorIr::Web("Tomato".to_owned())),
            ProfileId::V8_3_27,
        ),
        (
            "Color",
            StyleValueIr::Color(ColorIr::Windows("WindowBackground".to_owned())),
            ProfileId::V8_3_27,
        ),
        (
            "Color",
            StyleValueIr::Color(ColorIr::Style("FormBackColor".to_owned())),
            ProfileId::V8_3_27,
        ),
        (
            "Color",
            StyleValueIr::Color(ColorIr::Style("CustomBaseColor".to_owned())),
            ProfileId::V8_3_27,
        ),
        (
            "Color",
            StyleValueIr::Color(ColorIr::Palette("Violet".to_owned())),
            ProfileId::V8_5_1,
        ),
        (
            "Font",
            StyleValueIr::Font(FontIr {
                explicit_zero_line_height: false,
                kind: FontKindIr::Absolute,
                reference: None,
                face_name: Some("Arial".to_owned()),
                height: Some(10),
                bold: Some(true),
                italic: Some(false),
                underline: Some(false),
                strikeout: Some(false),
                scale: Some(100),
            }),
            ProfileId::V8_3_27,
        ),
        (
            "Font",
            StyleValueIr::Font(FontIr {
                explicit_zero_line_height: false,
                kind: FontKindIr::StyleItem,
                reference: Some(ibcmd_ir::ir::FontReference::Name(
                    "style:NormalTextFont".to_owned(),
                )),
                face_name: None,
                height: Some(11),
                bold: Some(true),
                italic: None,
                underline: None,
                strikeout: None,
                scale: None,
            }),
            ProfileId::V8_3_27,
        ),
        (
            "Font",
            StyleValueIr::Font(FontIr {
                explicit_zero_line_height: false,
                kind: FontKindIr::StyleItem,
                reference: Some(ibcmd_ir::ir::FontReference::Name(
                    "style:CustomBaseFont".to_owned(),
                )),
                face_name: None,
                height: None,
                bold: None,
                italic: Some(true),
                underline: None,
                strikeout: None,
                scale: Some(120),
            }),
            ProfileId::V8_3_27,
        ),
        (
            "Font",
            StyleValueIr::Font(FontIr {
                explicit_zero_line_height: false,
                kind: FontKindIr::WindowsFont,
                reference: Some(ibcmd_ir::ir::FontReference::Name(
                    "sys:DefaultGUIFont".to_owned(),
                )),
                face_name: None,
                height: Some(9),
                bold: None,
                italic: None,
                underline: None,
                strikeout: None,
                scale: None,
            }),
            ProfileId::V8_3_27,
        ),
        (
            "Font",
            StyleValueIr::Font(FontIr {
                explicit_zero_line_height: false,
                kind: FontKindIr::AutoFont,
                reference: None,
                face_name: None,
                height: None,
                bold: None,
                italic: None,
                underline: None,
                strikeout: None,
                scale: None,
            }),
            ProfileId::V8_3_27,
        ),
        (
            "Border",
            StyleValueIr::Border(BorderIr {
                style: "Single".to_owned(),
                width: 2,
            }),
            ProfileId::V8_3_27,
        ),
    ];

    for (idx, (type_name, value, min_profile)) in cases.into_iter().enumerate() {
        let mut obj = IrObject::new(ObjectKind::StyleItem, U1);
        obj.set(md::F_NAME, IrValue::Str(format!("SampleStyle{idx}")));
        obj.set(md::F_SYNONYM, IrValue::Localized(vec![]));
        obj.set(md::F_COMMENT, IrValue::Str(String::new()));
        obj.set(si::F_TYPE, IrValue::Enum(Some(type_name.to_owned())));
        obj.set(si::F_VALUE, IrValue::StyleValue(value));

        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            if profile < min_profile {
                assert_palette_rejected_by_explicit_targets(&obj);
                assert!(
                    encode_style_item_row(&obj, profile, &resolver).is_err(),
                    "case {idx} must fail closed on {profile:?}"
                );
                assert!(
                    encode_metadata_xml_with_resolver(&obj, profile, &resolver).is_err(),
                    "case {idx} XML must fail closed on {profile:?}"
                );
                continue;
            }
            let row = encode_style_item_row(&obj, profile, &resolver).unwrap();
            let empty = MapResolver::default();
            let from_row = decode_style_item_row(&row, profile, &empty).unwrap();
            let back = encode_style_item_row(&from_row, profile, &empty).unwrap();
            assert_eq!(row, back);
            assert_eq!(
                decode_style_item_row(&back, profile, &empty)
                    .unwrap()
                    .fields,
                from_row.fields
            );
            let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
            assert_eq!(
                encode_metadata_xml_with_resolver(&from_row, profile, &resolver).unwrap(),
                xml
            );
            assert_eq!(
                encode_edt_mdo_with_resolver(&from_row, profile, &resolver).unwrap(),
                encode_edt_mdo_with_resolver(&obj, profile, &resolver).unwrap()
            );
            if type_name == "Font" {
                let aliased = xml
                    .replace("xmlns:xsi=", "xmlns:i=")
                    .replace("xsi:type", "i:type");
                let font = decode_metadata_xml_with_resolver(
                    aliased.as_bytes(),
                    ObjectKind::StyleItem,
                    profile,
                    true,
                    &resolver,
                )
                .unwrap();
                assert_eq!(font.fields, obj.fields);
            }
            let from_xml = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                ObjectKind::StyleItem,
                profile,
                true,
                &resolver,
            )
            .unwrap();
            assert_eq!(
                from_xml.fields, obj.fields,
                "xml mismatch case {idx}@{profile:?}"
            );

            let mdo = encode_edt_mdo_with_resolver(&obj, profile, &resolver).unwrap();
            let from_mdo = decode_edt_mdo_with_resolver(
                mdo.as_bytes(),
                ObjectKind::StyleItem,
                profile,
                &resolver,
            )
            .unwrap();
            assert_edt_fields_match(&from_mdo, &obj);
        }
    }

    // Historical V0–V3 headers in `{1, {3, 0, <value>, <header>}, 0}`.
    for header in historical_headers(U1, "LegacyStyle") {
        let raw = parse(&format!(
            "{{1,{{3,0,{{\"#\",{},2,{{3,0,{{0}}}}}},{header}}},0}}",
            si::COLOR_TYPE_UUID
        ));
        let decoded = decode_style_item_row(&raw, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            decoded.get(si::F_VALUE),
            Some(&IrValue::StyleValue(StyleValueIr::Color(ColorIr::Rgb {
                r: 0,
                g: 0,
                b: 0
            })))
        );
        let reencoded = encode_style_item_row(&decoded, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            reencoded,
            parse(&format!(
                "{{1,{{3,0,{{\"#\",{},2,{{3,0,{{0}}}}}},{}}},0}}",
                si::COLOR_TYPE_UUID,
                canonical_header(U1, "LegacyStyle")
            ))
        );
    }
}

#[test]
fn style_item_honors_xsi_type_with_any_prefix() {
    let resolver = MapResolver::default();
    // Mismatched `<Type>Font</Type>` carrying `<Value xsi:type="v8ui:Color">`.
    let mismatched_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">
	<StyleItem uuid="{U1}">
		<Properties>
			<Name>MismatchedStyle</Name>
			<Synonym/>
			<Comment/>
			<Type>Font</Type>
			<Value xsi:type="v8ui:Color">#112233</Value>
		</Properties>
	</StyleItem>
</MetaDataObject>"#
    );
    let decode = |xml: &str| {
        decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::StyleItem,
            ProfileId::V8_3_27,
            true,
            &resolver,
        )
    };
    let ir = decode(&mismatched_xml).unwrap();
    assert_eq!(
        ir.get(si::F_TYPE),
        Some(&IrValue::Enum(Some("Font".to_owned())))
    );
    assert_eq!(
        ir.get(si::F_VALUE),
        Some(&IrValue::StyleValue(StyleValueIr::Color(ColorIr::Rgb {
            r: 0x11,
            g: 0x22,
            b: 0x33
        })))
    );
    let row = encode_style_item_row(&ir, ProfileId::V8_3_27, &resolver).unwrap();
    let round_tripped = decode_style_item_row(&row, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(round_tripped.fields, ir.fields);

    let aliased = mismatched_xml
        .replace("xmlns:xsi=", "xmlns:i=")
        .replace("xsi:type", "i:type");
    assert_eq!(decode(&aliased).unwrap().fields, ir.fields);
    let shadowed = aliased.replace("<Value ", r#"<Value xmlns:i="urn:other" "#);
    assert!(decode(&shadowed).is_err());
}

fn assert_palette_rejected_by_explicit_targets(obj: &IrObject) {
    for target in [md::WriteTarget::V3, md::WriteTarget::V4] {
        assert!(encode_metadata_xml_to(obj, ProfileId::V8_3_27, target).is_err());
        assert!(encode_edt_mdo_to(obj, ProfileId::V8_3_27, target).is_err());
        encode_metadata_xml_to(obj, ProfileId::V8_5_1, target).unwrap();
        encode_edt_mdo_to(obj, ProfileId::V8_5_1, target).unwrap();
    }
}

// ---------------------------------------------------------------------------
// 7. PaletteColor (8.5.1+ / XML 2.21+)
// ---------------------------------------------------------------------------

#[test]
fn palette_color_round_trips_on_8_5_1_and_fails_closed_on_8_3_27() {
    let mut resolver = MapResolver::default();
    resolver.insert("StyleItem.CustomBaseColor", U2);

    let colors = [
        ColorIr::Rgb {
            r: 0xFF,
            g: 0xEC,
            b: 0x9D,
        },
        ColorIr::Palette("Violet".to_owned()),
        ColorIr::Palette("Gray".to_owned()),
        ColorIr::Web("MistyRose".to_owned()),
        ColorIr::Windows("WindowBackground".to_owned()),
        ColorIr::Style("FormBackColor".to_owned()),
        ColorIr::Style("CustomBaseColor".to_owned()),
        ColorIr::Auto,
    ];

    for (idx, color) in colors.into_iter().enumerate() {
        let mut obj = IrObject::new(ObjectKind::PaletteColor, U1);
        obj.set(md::F_NAME, IrValue::Str(format!("SamplePalette{idx}")));
        obj.set(md::F_SYNONYM, IrValue::Localized(vec![]));
        obj.set(md::F_COMMENT, IrValue::Str(String::new()));
        obj.set(pc::F_COLOR, IrValue::Color(color.clone()));

        // Fail closed on 8.3.27.
        assert_palette_rejected_by_explicit_targets(&obj);
        assert!(encode_palette_color_row(&obj, ProfileId::V8_3_27, &resolver).is_err());
        assert!(encode_metadata_xml_with_resolver(&obj, ProfileId::V8_3_27, &resolver).is_err());

        // Round-trip on 8.5.1 / XML 2.21.
        let row = encode_palette_color_row(&obj, ProfileId::V8_5_1, &resolver).unwrap();
        if matches!(
            color,
            ColorIr::Rgb {
                r: 0xFF,
                g: 0xEC,
                b: 0x9D
            }
        ) {
            // BGR encoding: 0x9DECFF = 10349823, 8.5.1 color tuple `{4,0,{10349823},0}`.
            assert_eq!(
                row,
                parse(&format!(
                    "{{1,{{0,{},{{4,0,{{10349823}},0}}}},0}}",
                    canonical_header(U1, "SamplePalette0")
                ))
            );
        }
        let empty = MapResolver::default();
        let profile = ProfileId::V8_5_1;
        let from_row = decode_palette_color_row(&row, profile, &empty).unwrap();
        let back = encode_palette_color_row(&from_row, profile, &empty).unwrap();
        assert_eq!(row, back);
        assert_eq!(
            decode_palette_color_row(&back, profile, &empty)
                .unwrap()
                .fields,
            from_row.fields
        );
        assert_eq!(
            encode_metadata_xml_with_resolver(&from_row, profile, &resolver).unwrap(),
            encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap()
        );
        assert_eq!(
            encode_edt_mdo_with_resolver(&from_row, profile, &resolver).unwrap(),
            encode_edt_mdo_with_resolver(&obj, profile, &resolver).unwrap()
        );
        let xml = encode_metadata_xml_with_resolver(&obj, ProfileId::V8_5_1, &resolver).unwrap();
        assert!(xml.contains("version=\"2.21\""));
        let from_xml = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::PaletteColor,
            ProfileId::V8_5_1,
            true,
            &resolver,
        )
        .unwrap();
        assert_eq!(from_xml.fields, obj.fields);

        let mdo = encode_edt_mdo_with_resolver(&obj, ProfileId::V8_5_1, &resolver).unwrap();
        let from_mdo = decode_edt_mdo_with_resolver(
            mdo.as_bytes(),
            ObjectKind::PaletteColor,
            ProfileId::V8_5_1,
            &resolver,
        )
        .unwrap();
        assert_edt_fields_match(&from_mdo, &obj);
    }

    // Historical V0–V3 headers decode cleanly on 8.5.1.
    for header in historical_headers(U1, "LegacyPal") {
        let raw = parse(&format!("{{1,{{0,{header},{{4,0,{{10349823}},0}}}},0}}"));
        let decoded = decode_palette_color_row(&raw, ProfileId::V8_5_1, &resolver).unwrap();
        assert_eq!(
            decoded.get(pc::F_COLOR),
            Some(&IrValue::Color(ColorIr::Rgb {
                r: 0xFF,
                g: 0xEC,
                b: 0x9D
            }))
        );
    }
}

// ---------------------------------------------------------------------------
// 8. Interface (inverted Switchable, multiline CRLF, fail-closed)
// ---------------------------------------------------------------------------

#[test]
fn interface_round_trips_inverted_switchable_multiline_and_rejects_malformed() {
    let resolver = MapResolver::default();
    for (switchable, wire_code) in [("true", "0"), ("false", "1")] {
        let mut obj = IrObject::new(ObjectKind::Interface, U1);
        obj.set(md::F_NAME, IrValue::Str("SampleInterface".to_owned()));
        obj.set(
            md::F_SYNONYM,
            IrValue::Localized(vec![("en".to_owned(), "Sample Interface".to_owned())]),
        );
        obj.set(
            md::F_COMMENT,
            IrValue::Str("Line one\r\nLine two".to_owned()),
        );
        obj.set(
            iface::F_SWITCHABLE,
            IrValue::Enum(Some(switchable.to_owned())),
        );

        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let row = encode_interface_row(&obj, profile, &resolver).unwrap();
            let body = row.as_list().unwrap()[1].as_list().unwrap();
            assert_eq!(body[0].as_atom(), Some("7"));
            assert_eq!(body[1].as_atom(), Some(wire_code));
            assert_eq!(body[3].as_atom(), Some("1"));
            assert_eq!(
                body[2].as_list().unwrap()[4].as_str(),
                Some("Line one\r\r\nLine two")
            );

            let from_row = decode_interface_row(&row, profile, &resolver).unwrap();
            assert_eq!(from_row.fields, obj.fields);

            let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
            assert!(xml.contains(&format!("<Switchable>{switchable}</Switchable>")));
            assert!(xml.contains("<Comment>Line one\r\nLine two</Comment>"));
            let from_xml = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                ObjectKind::Interface,
                profile,
                true,
                &resolver,
            )
            .unwrap();
            assert_eq!(from_xml.fields, obj.fields);

            let mdo = encode_edt_mdo_with_resolver(&obj, profile, &resolver).unwrap();
            let from_mdo = decode_edt_mdo_with_resolver(
                mdo.as_bytes(),
                ObjectKind::Interface,
                profile,
                &resolver,
            )
            .unwrap();
            assert_edt_fields_match(&from_mdo, &obj);
        }
    }

    // Fail-closed checks on malformed Interface rows.
    let valid_hdr = canonical_header(U1, "ValidIface");
    for bad in [
        format!("{{1,{{8,0,{valid_hdr},1}},0}}"),
        format!("{{1,{{7,2,{valid_hdr},1}},0}}"),
        format!("{{1,{{7,0,{valid_hdr},9}},0}}"),
        format!("{{1,{{7,0,{},1}},0}}", canonical_header(NIL, "ValidIface")),
        format!("{{1,{{7,0,{},1}},0}}", canonical_header(U1, "")),
        format!("{{1,{{7,0,{},1}},0}}", canonical_header(U1, "Nested.Name")),
    ] {
        let row = parse(&bad);
        assert!(
            decode_interface_row(&row, ProfileId::V8_3_27, &resolver).is_err(),
            "malformed Interface row admitted: {bad}"
        );
    }
}

#[test]
fn stored_style_identity_survives_rename_to_builtin() {
    let empty = MapResolver::default();
    let mut renamed = MapResolver::default();
    renamed.insert("StyleItem.FormBackColor", U2);
    let row = parse(&format!("{{3,3,{{0,{U2}}}}}"));
    let color = ibcmd_ir::style_codec::decode_color_brace(&row, &empty, "color").unwrap();
    let back =
        ibcmd_ir::style_codec::encode_color_brace(&color, ProfileId::V8_3_27, &renamed, "color")
            .unwrap();
    assert_eq!(row, back);
}

#[test]
fn absolute_font_revision_seven_zero_mask_preserves_explicit_fields() {
    use ibcmd_ir::style_codec::decode_font_brace;
    let read = |rev, mask| {
        let row = parse(&format!(
            r#"{{{rev},0,{mask},120,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,100}}"#
        ));
        decode_font_brace(&row, &MapResolver::default(), "StyleItem.Value")
    };
    let expected = read(7, 575).unwrap();
    assert_eq!(expected.height, Some(12));
    assert_eq!(expected.face_name.as_deref(), Some("Arial"));
    assert_eq!(expected.bold, Some(true));
    assert_eq!(read(7, 0).unwrap(), expected);
    assert!(read(7, 1).is_err());
    assert!(read(8, 0).is_err());
    for index in [4, 5, 6, 11, 12, 13, 14, 15, 17] {
        let mut opaque = parse(r#"{7,0,0,120,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,100}"#);
        opaque.as_list_mut().unwrap()[index] = parse("{999}");
        assert!(decode_font_brace(&opaque, &MapResolver::default(), "StyleItem.Value").is_err());
    }
    let extra = parse(r#"{7,0,0,120,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,100,0}"#);
    assert!(decode_font_brace(&extra, &MapResolver::default(), "StyleItem.Value").is_err());
}
