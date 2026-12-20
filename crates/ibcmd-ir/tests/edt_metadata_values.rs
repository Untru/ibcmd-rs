//! Regression coverage for the application metadata EDT bindings.
use anyhow::Result;
use ibcmd_format_schema::{
    ObjectKind as K, ProfileId, basic_feature as attr, common_attribute as ca,
};
use ibcmd_ir::{
    IrObject, IrValue, TypedValueIr,
    edt_codec::{decode_edt_mdo, encode_edt_mdo},
    xml_codec::{decode_metadata_xml, encode_metadata_xml},
};

const PROFILE: ProfileId = ProfileId::V8_5_1;

fn read(kind: K, body: &str) -> Result<IrObject> {
    let tag = kind.edt_mdo_root().unwrap();
    let mdo = format!(
        r#"<{tag} xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"
        xmlns:core="http://g5.1c.ru/v8/dt/mcore" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
        uuid="10000000-0000-4000-8000-000000000001"><name>Sample</name>{body}</{tag}>"#
    );
    decode_edt_mdo(mdo.as_bytes(), kind, PROFILE)
}

#[test]
fn fill_values_survive_all_application_attribute_bindings() -> Result<()> {
    for (owner, tag) in [
        (K::ChartOfAccounts, "accountingFlags"),
        (K::ChartOfAccounts, "extDimensionAccountingFlags"),
        (K::Task, "addressingAttributes"),
        (K::Report, "attributes"),
        (K::DataProcessor, "attributes"),
    ] {
        let mut body = format!(
            r#"<{tag} uuid="10000000-0000-4000-8000-000000000002"><name>Flag</name>
            <fillValue xsi:type="core:BooleanValue"><value>true</value></fillValue></{tag}>"#
        );
        if tag == "attributes" {
            body = format!(
                r#"<tabularSections uuid="10000000-0000-4000-8000-000000000003"><name>Rows</name>{body}</tabularSections>"#
            );
        }
        let object = read(owner, &body)?;
        let edt = encode_edt_mdo(&object, PROFILE)?;
        let restored = decode_edt_mdo(edt.as_bytes(), owner, PROFILE)?;
        let field = if tag == "attributes" {
            &restored.children[0].children[0]
        } else {
            &restored.children[0]
        };
        assert_eq!(
            field.get(attr::F_FILL_VALUE),
            Some(&IrValue::TypedValue(TypedValueIr::Bool(true)))
        );
        if owner == K::Task {
            assert_eq!(
                field
                    .get(attr::F_FULL_TEXT_SEARCH)
                    .and_then(IrValue::as_str),
                Some("DontUse")
            );
            assert!(!edt.contains("<fullTextSearch>"));
        }
    }
    Ok(())
}

#[test]
fn common_attribute_defaults_do_not_override_explicit_dont_use() -> Result<()> {
    for (mode, fields) in [
        ("Separate", ""),
        (
            "DontUse",
            concat!(
                "<usersSeparation>DontUse</usersSeparation>",
                "<authenticationSeparation>DontUse</authenticationSeparation>",
                "<configurationExtensionsSeparation>DontUse</configurationExtensionsSeparation>"
            ),
        ),
    ] {
        let object = read(K::CommonAttribute, fields)?;
        let mdo = encode_edt_mdo(&object, PROFILE)?;
        let restored = decode_edt_mdo(mdo.as_bytes(), K::CommonAttribute, PROFILE)?;
        for id in [
            ca::F_USERS_SEPARATION,
            ca::F_AUTHENTICATION_SEPARATION,
            ca::F_CONFIGURATION_EXTENSIONS_SEPARATION,
        ] {
            assert_eq!(restored.get(id).and_then(IrValue::as_str), Some(mode));
        }
    }
    Ok(())
}

#[test]
fn adopted_enum_distinguishes_empty_and_inherited_synonyms() -> Result<()> {
    let source = include_bytes!(
        "../../ibcmd-edt/tests/fixtures/extension-adoption/adopted-enum/ProbeEnum.mdo"
    );
    let mut xml = encode_metadata_xml(&decode_edt_mdo(source, K::Enum, PROFILE)?, PROFILE)?;
    // Empty the two checked synonyms while retaining the inherited one on First.
    for _ in 0..2 {
        let start = xml.find("<Synonym>").unwrap();
        let end = xml.find("</Synonym>").unwrap() + "</Synonym>".len();
        xml.replace_range(start..end, "<Synonym/>");
    }
    let object = decode_metadata_xml(xml.as_bytes(), K::Enum, PROFILE, true)?;
    let mdo = encode_edt_mdo(&object, PROFILE)?;
    assert_eq!(mdo.matches("<synonym/>").count(), 2);
    assert_eq!(mdo.matches("<synonym>Extended</synonym>").count(), 2);
    let restored = decode_edt_mdo(mdo.as_bytes(), K::Enum, PROFILE)?;
    assert_eq!(encode_metadata_xml(&restored, PROFILE)?, xml);
    Ok(())
}

#[test]
fn enum_color_domain_and_malformed_designer_text() -> Result<()> {
    let item = |color: &str| {
        read(
            K::Enum,
            &format!(
                r#"<enumValues uuid="10000000-0000-4000-8000-000000000004"><name>Choice</name>{color}</enumValues>"#
            ),
        )
    };
    assert!(item(r#"<color xsi:type="core:ColorDef"><red>1</red></color>"#).is_err());
    let palette = item(r#"<color xsi:type="core:ColorRef"><color>Palette.Blue</color></color>"#)?;
    let xml = encode_metadata_xml(&palette, PROFILE)?;
    assert!(xml.contains("<Color>pal:Blue</Color>"));
    // Six bytes, with a multibyte character across the first RGB component boundary.
    let malformed = xml.replace("pal:Blue", "#1é234");
    let object = decode_metadata_xml(malformed.as_bytes(), K::Enum, PROFILE, true)?;
    assert!(encode_edt_mdo(&object, PROFILE).is_err());
    Ok(())
}
