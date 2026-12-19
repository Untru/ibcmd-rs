//! Direct EDT input distinguishes a checked property from an inherited value.
use ibcmd_format_schema::{
    ObjectKind, ProfileId, basic_db_object::F_STANDARD_ATTRIBUTES, catalog::F_CODE_LENGTH,
    md_object::F_OBJECT_BELONGING,
};
use ibcmd_ir::{
    IrObject, IrValue, ObjectBelonging,
    edt_codec::{decode_edt_mdo, encode_edt_mdo},
};

const PROFILE: ProfileId = ProfileId::V8_3_27;

fn adopted_catalog(controls: &str, properties: &str) -> IrObject {
    let source = format!(
        r#"<Catalog uuid="10000000-0000-4000-8000-000000000001">
        <name>Items</name><objectBelonging>Adopted</objectBelonging>
        <extension xsi:type="mdclassExtension:CatalogExtension">{controls}</extension>
        {properties}
    </Catalog>"#
    );
    decode_edt_mdo(source.as_bytes(), ObjectKind::Catalog, PROFILE).unwrap()
}

#[test]
fn unchecked_value_does_not_create_a_control() {
    let properties = "<codeLength>9</codeLength>";
    let inherited = adopted_catalog("", properties);
    assert!(
        inherited
            .header
            .as_ref()
            .unwrap()
            .property_states
            .is_empty()
    );
    assert!(
        !encode_edt_mdo(&inherited, PROFILE)
            .unwrap()
            .contains("<codeLength>")
    );
    let checked = adopted_catalog("<codeLength>Checked</codeLength>", properties);
    assert_eq!(
        checked.get(F_CODE_LENGTH).and_then(IrValue::as_int),
        Some(9)
    );
    assert!(
        encode_edt_mdo(&checked, PROFILE)
            .unwrap()
            .contains("<codeLength>Checked</codeLength>")
    );
}

#[test]
fn checked_empty_standard_attributes_are_distinct_from_omission() {
    let control = "<standardAttributes>Checked</standardAttributes>";
    let checked = adopted_catalog(control, "");
    assert_eq!(
        checked.get(F_STANDARD_ATTRIBUTES),
        Some(&IrValue::StandardAttributes(vec![]))
    );
    assert!(encode_edt_mdo(&checked, PROFILE).unwrap().contains(control));
    assert_eq!(adopted_catalog("", "").get(F_STANDARD_ATTRIBUTES), None);
}

#[test]
fn extension_namespaces_cover_adopted_grandchildren() {
    let source = br#"<Document uuid="10000000-0000-4000-8000-000000000001">
        <name>Order</name>
        <tabularSections uuid="10000000-0000-4000-8000-000000000002"><name>Items</name>
            <attributes uuid="10000000-0000-4000-8000-000000000003">
                <name>Ready</name><objectBelonging>Adopted</objectBelonging>
                <extension xsi:type="mdclassExtension:BasicFeatureExtension">
                    <typeExtension><types><state>Checked</state><type>Boolean</type></types></typeExtension>
                </extension>
            </attributes>
        </tabularSections>
    </Document>"#;
    let document = decode_edt_mdo(source, ObjectKind::Document, PROFILE).unwrap();
    let edt = encode_edt_mdo(&document, PROFILE).unwrap();
    assert!(edt.contains("mdclassExtension:BasicFeatureExtension"));
    assert!(edt.contains("xmlns:mdclassExtension="));
    assert!(edt.contains("xmlns:xsi="));
}

#[test]
fn numeric_belonging_matches_the_ordinary_wire_tokens() {
    let mut owner = adopted_catalog("", "");
    for token in ["1", "Adopted", "adopted"] {
        owner.set(F_OBJECT_BELONGING, IrValue::Str(token.into()));
        assert!(owner.is_adopted());
        let edt = encode_edt_mdo(&owner, PROFILE).unwrap();
        let roundtrip = decode_edt_mdo(edt.as_bytes(), ObjectKind::Catalog, PROFILE).unwrap();
        assert_eq!(
            roundtrip.header.unwrap().belonging,
            ObjectBelonging::Adopted
        );
    }
    owner.set(F_OBJECT_BELONGING, IrValue::Str("0".into()));
    assert!(!owner.is_adopted());
}
