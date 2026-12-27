//! `MdObject` header revisions V0–V3 and target-revision writer projection.

use ibcmd_format_schema::md_object::{F_COMMENT, F_NAME, F_SYNONYM, MdHeaderRevision, WriteTarget};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, language as lang_schema};
use ibcmd_ir::brace_codec::{decode_tuple, encode_tuple, encode_tuple_to};
use ibcmd_ir::edt_codec::encode_edt_mdo_to;
use ibcmd_ir::ir::{IrObject, IrValue, MapResolver};
use ibcmd_ir::md_header::{
    ActionOnConfigurationExtensionChangeError, ActionOnConfigurationObjectMissing, MdObjectHeader,
    ObjectBelonging, PropertyState,
};
use ibcmd_ir::xml_codec::encode_metadata_xml_to;
use ibcmd_restructure::brace::{Brace, parse_row};

fn parse(text: &str) -> Brace {
    parse_row(text.as_bytes()).expect("valid brace literal")
}

const U: &str = "00090429-5429-451f-ab46-3a46bc232a60";
const P1: &str = "9595ddd6-e72c-47ad-a156-672db811628c";
const P2: &str = "b1053250-abe6-11d4-9434-004095e12fc7";
const BASE: &str = "640d7486-8abd-40aa-a244-2ed899b7225a";
const NIL: &str = "00000000-0000-0000-0000-000000000000";

#[test]
fn v0_form_header_decodes_to_canonical_v3_with_defaults() {
    let raw = format!("{{0,{{0,0,{U}}},\"ФормаДокумента\",{{1,\"ru\",\"Форма документа\"}},\"\"}}");
    let header = MdObjectHeader::decode(&parse(&raw)).unwrap();
    assert_eq!(header.uuid, U);
    assert_eq!(header.name, "ФормаДокумента");
    assert_eq!(
        header.synonym,
        vec![("ru".to_owned(), "Форма документа".to_owned())]
    );
    assert_eq!(header.comment, "");
    assert_eq!(header.belonging, ObjectBelonging::Native);
    assert_eq!(header.extended_configuration_object, None);
    assert!(header.property_states.is_empty());
    assert!(header.added_values.is_empty());

    let v3 = header.encode().unwrap();
    let expected = parse(&format!(
        "{{3,{{1,0,{U}}},\"ФормаДокумента\",{{1,\"ru\",\"Форма документа\"}},\"\",0,0,{NIL},0}}"
    ));
    assert_eq!(v3, expected);
}

#[test]
fn v0_configuration_wrapper_header_decodes_and_encodes_v3() {
    let wrapped = format!("{{0,{{0,{{0,0,{U}}},\"Конфигурация\",{{0}},\"\"}}}}");
    let header = MdObjectHeader::decode(&parse(&wrapped)).unwrap();
    assert_eq!(header.uuid, U);
    assert_eq!(header.name, "Конфигурация");
    assert_eq!(
        header.encode().unwrap(),
        parse(&format!(
            "{{3,{{1,0,{U}}},\"Конфигурация\",{{0}},\"\",0,0,{NIL},0}}"
        ))
    );
}

#[test]
fn v0_in_language_tuple_decodes_through_schema_codec_and_writes_v3() {
    let tuple = parse(&format!(
        "{{0,{{0,{{0,0,{U}}},\"Русский\",{{1,\"ru\",\"Русский\"}},\"\"}},\"ru\"}}"
    ));
    let schema = ResolvedSchema::resolve(ObjectKind::Language, ProfileId::V8_3_27);
    let resolver = MapResolver::default();
    let object = decode_tuple(&tuple, &schema, &resolver).unwrap();
    assert_eq!(object.uuid, U);
    assert_eq!(
        object.get(lang_schema::F_NAME),
        Some(&IrValue::Str("Русский".to_owned()))
    );
    let encoded = encode_tuple(&object, &schema, &resolver).unwrap();
    let expected = parse(&format!(
        "{{0,{{3,{{1,0,{U}}},\"Русский\",{{1,\"ru\",\"Русский\"}},\"\",0,0,{NIL},0}},\"ru\"}}"
    ));
    assert_eq!(encoded, expected);
}

#[test]
fn v1_legacy_pairs_are_validated_and_dropped_into_v3_defaults() {
    for identity in [format!("{{0,0,{U}}}"), format!("{{1,0,{U}}}")] {
        let raw = format!("{{1,{identity},\"Имя\",{{0}},\"\",0,1,{P1},3}}");
        let header = MdObjectHeader::decode(&parse(&raw)).unwrap();
        assert_eq!(header.belonging, ObjectBelonging::Native);
        assert!(header.property_states.is_empty());
        assert_eq!(
            header.encode().unwrap(),
            parse(&format!("{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",0,0,{NIL},0}}"))
        );
    }
}

#[test]
fn v2_native_header_drops_legacy_property_states_into_v3_defaults() {
    let raw = format!("{{2,{{1,0,{U}}},\"Конфигурация\",{{0}},\"\",0,2,{P1},3,{P2},3,{NIL}}}");
    let header = MdObjectHeader::decode(&parse(&raw)).unwrap();
    assert_eq!(header.belonging, ObjectBelonging::Native);
    assert!(header.property_states.is_empty());
    assert_eq!(header.extended_configuration_object, None);
    assert_eq!(
        header.encode().unwrap(),
        parse(&format!(
            "{{3,{{1,0,{U}}},\"Конфигурация\",{{0}},\"\",0,0,{NIL},0}}"
        ))
    );
}

#[test]
fn v2_adopted_header_gets_v3_added_values_default() {
    let raw = format!("{{2,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,2,{P1},2,{P2},3,{BASE}}}");
    let header = MdObjectHeader::decode(&parse(&raw)).unwrap();
    assert_eq!(header.belonging, ObjectBelonging::Adopted);
    assert_eq!(header.property_states.len(), 2);
    assert_eq!(
        header.property_states[0],
        (P1.to_owned(), PropertyState::Recorded)
    );
    assert_eq!(
        header.property_states[1],
        (P2.to_owned(), PropertyState::Extended)
    );
    assert_eq!(header.extended_configuration_object.as_deref(), Some(BASE));
    assert!(header.added_values.is_empty());

    let v3 = header.encode().unwrap();
    assert_eq!(
        v3,
        parse(&format!(
            "{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,2,{P1},2,{P2},3,{BASE},0}}"
        ))
    );
}

#[test]
fn v3_adopted_roundtrips_and_v2_downgrade_drops_added_values() {
    let raw = format!(
        "{{3,{{1,0,{U}}},\"Владелец\",{{0}},\"\",1,2,{P1},2,{P2},3,{BASE},1,{P2},3,{{\"Pattern\"}}}}"
    );
    let node = parse(&raw);
    let header = MdObjectHeader::decode(&node).unwrap();
    assert_eq!(header.added_values.len(), 1);
    assert_eq!(header.added_values[0].0, P2);
    assert_eq!(header.added_values[0].1, PropertyState::Extended);
    assert_eq!(header.added_values[0].2, parse("{\"Pattern\"}"));
    assert_eq!(header.encode().unwrap(), node);

    let v2 = header.encode_to(MdHeaderRevision::V2).unwrap();
    assert_eq!(
        v2,
        parse(&format!(
            "{{2,{{1,0,{U}}},\"Владелец\",{{0}},\"\",1,2,{P1},2,{P2},3,{BASE}}}"
        ))
    );
    let back = MdObjectHeader::decode(&v2).unwrap();
    assert!(back.added_values.is_empty());
    assert_eq!(back.encode().unwrap().as_list().unwrap().len(), 13);
}

#[test]
fn nil_extended_uuid_means_identity_mapping() {
    let raw = format!("{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,1,{P1},2,{NIL},0}}");
    let header = MdObjectHeader::decode(&parse(&raw)).unwrap();
    assert_eq!(header.belonging, ObjectBelonging::Adopted);
    assert_eq!(header.extended_configuration_object, None);
    assert_eq!(
        header.encode().unwrap(),
        parse(&format!(
            "{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,1,{P1},2,{NIL},0}}"
        ))
    );
}

#[test]
fn v4_native_and_adopted_headers_round_trip_preserving_tail() {
    let native = format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",0,0,{NIL},0,0,3}}");
    let node = parse(&native);
    let (revision, header) = MdObjectHeader::decode_with_revision(&node).unwrap();
    assert_eq!(revision, MdHeaderRevision::V4);
    assert_eq!(header.belonging, ObjectBelonging::Native);
    assert!(header.manual_check_properties.is_empty());
    assert_eq!(
        header.action_on_configuration_object_missing,
        ActionOnConfigurationObjectMissing::Auto
    );
    assert_eq!(header.encode_to(MdHeaderRevision::V4).unwrap(), node);
    assert_eq!(
        header.encode().unwrap(),
        parse(&format!("{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",0,0,{NIL},0}}"))
    );

    let adopted = format!(
        "{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,2,{P1},2,{P2},3,{BASE},1,{P2},3,{{\"Pattern\"}},2,{P1},{P2},1}}"
    );
    let node = parse(&adopted);
    let (revision, header) = MdObjectHeader::decode_with_revision(&node).unwrap();
    assert_eq!(revision, MdHeaderRevision::V4);
    assert_eq!(header.belonging, ObjectBelonging::Adopted);
    assert_eq!(header.extended_configuration_object.as_deref(), Some(BASE));
    assert_eq!(
        header.manual_check_properties,
        vec![P1.to_owned(), P2.to_owned()]
    );
    assert_eq!(
        header.action_on_configuration_object_missing,
        ActionOnConfigurationObjectMissing::Warning
    );
    assert_eq!(header.encode_to(MdHeaderRevision::V4).unwrap(), node);
    let v3 = header.encode().unwrap();
    assert_eq!(
        v3,
        parse(&format!(
            "{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,2,{P1},2,{P2},3,{BASE},1,{P2},3,{{\"Pattern\"}}}}"
        ))
    );
    let back = MdObjectHeader::decode(&v3).unwrap();
    assert!(back.manual_check_properties.is_empty());
    assert_eq!(
        back.action_on_configuration_object_missing,
        ActionOnConfigurationObjectMissing::Auto
    );

    let minimal_adopted =
        format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,2,{P1},2,{P2},2,{BASE},0,0,0}}");
    let header = MdObjectHeader::decode(&parse(&minimal_adopted)).unwrap();
    assert_eq!(
        header.action_on_configuration_object_missing,
        ActionOnConfigurationObjectMissing::Error
    );
    assert_eq!(
        header.encode_to(MdHeaderRevision::V4).unwrap(),
        parse(&minimal_adopted)
    );
    assert_eq!(
        ActionOnConfigurationObjectMissing::from_xml("Ignore"),
        Some(ActionOnConfigurationObjectMissing::Ignore)
    );
    assert_eq!(
        ActionOnConfigurationExtensionChangeError::parse("2"),
        Some(ActionOnConfigurationExtensionChangeError::Ignore)
    );
}

#[test]
fn malformed_and_unknown_headers_fail_closed() {
    let invalid = [
        // Unknown revision.
        format!("{{9,{{1,0,{U}}},\"Имя\",{{0}},\"\"}}"),
        // V4 native object cannot carry manual checks or non-default action.
        format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",0,0,{NIL},0,1,{P1},3}}"),
        format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",0,0,{NIL},0,0,2}}"),
        // V4 adopted with truncated, invalid or trailing fields.
        format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,0,{NIL},0,0}}"),
        format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,0,{NIL},0,1,not-a-uuid,3}}"),
        format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,0,{NIL},0,0,4}}"),
        format!("{{4,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,0,{NIL},0,0,3,0}}"),
        format!("{{4,{{0,0,{U}}},\"Имя\",{{0}},\"\",1,0,{NIL},0,0,3}}"),
        // V0 cannot use the current identity.
        format!("{{0,{{1,0,{U}}},\"Имя\",{{0}},\"\"}}"),
        // Trailing field after V0 header.
        format!("{{0,{{0,0,{U}}},\"Имя\",{{0}},\"\",0}}"),
        // V2 adopted with trailing added-values section.
        format!("{{2,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,1,{P1},2,{NIL},0}}"),
        // Conflict: uncontrolled and controlled states for one property.
        format!("{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,2,{P1},0,{P1},2,{NIL},0}}"),
        // Added value for an uncontrolled property.
        format!("{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,1,{P1},0,{NIL},1,{P1},3,{{\"U\"}}}}"),
        // Unknown property state.
        format!("{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,1,{P1},9,{NIL},0}}"),
        // State 4 is only allowed for the two known notify properties.
        format!("{{3,{{1,0,{U}}},\"Имя\",{{0}},\"\",1,1,{P2},4,{NIL},0}}"),
    ];
    for raw in invalid {
        assert!(
            MdObjectHeader::decode(&parse(&raw)).is_err(),
            "must reject {raw}"
        );
    }
}

#[test]
fn legacy_revisions_are_decode_only() {
    let header = MdObjectHeader::native(U, "Имя", vec![], "");
    assert!(header.encode_to(MdHeaderRevision::V0).is_err());
    assert!(header.encode_to(MdHeaderRevision::V1).is_err());
    for target in [WriteTarget::V3, WriteTarget::V4] {
        let brace = encode_tuple_to(
            &header_ir_object(),
            &ResolvedSchema::resolve(ObjectKind::Language, ProfileId::V8_3_27),
            &MapResolver::default(),
            target,
        )
        .unwrap();
        let items = brace.as_list().unwrap();
        assert_eq!(
            items[1].as_list().unwrap()[0].as_atom(),
            Some(if target == WriteTarget::V3 { "3" } else { "4" })
        );
    }
}

#[test]
fn style_pilot_uses_inherited_md_object_fields_without_transient_properties() {
    let mut style = IrObject::new(ObjectKind::Style, U);
    style.set(F_NAME, IrValue::Str("Стиль".to_owned()));
    style.set(
        F_SYNONYM,
        IrValue::Localized(vec![("ru".to_owned(), "Стиль".to_owned())]),
    );
    style.set(F_COMMENT, IrValue::Str(String::new()));

    // CF brace: `{3, <md header>}` inner tuple, canonical header V3.
    let schema = ResolvedSchema::resolve(ObjectKind::Style, ProfileId::V8_3_27);
    let resolver = MapResolver::default();
    let tuple = encode_tuple(&style, &schema, &resolver).unwrap();
    assert_eq!(
        tuple,
        parse(&format!(
            "{{3,{{3,{{1,0,{U}}},\"Стиль\",{{1,\"ru\",\"Стиль\"}},\"\",0,0,{NIL},0}}}}"
        ))
    );
    let decoded = decode_tuple(&tuple, &schema, &resolver).unwrap();
    assert_eq!(decoded.uuid, U);
    assert_eq!(decoded.get(F_NAME), Some(&IrValue::Str("Стиль".to_owned())));

    for target in [WriteTarget::V3, WriteTarget::V4] {
        let xml = encode_metadata_xml_to(&style, ProfileId::V8_3_27, target).unwrap();
        assert!(xml.contains("<Style uuid="), "{xml}");
        assert!(xml.contains("<Name>Стиль</Name>"), "{xml}");
        assert!(!xml.contains("suppressObject"), "{xml}");
        assert!(!xml.contains("<style"), "{xml}");

        let mdo = encode_edt_mdo_to(&style, ProfileId::V8_3_27, target).unwrap();
        assert!(mdo.contains("mdclass:Style"), "{mdo}");
        assert!(mdo.contains("<name>Стиль</name>"), "{mdo}");
        assert!(!mdo.contains("suppressObject"), "{mdo}");
        assert!(!mdo.contains("<style"), "{mdo}");
    }
}

fn header_ir_object() -> IrObject {
    let mut object = IrObject::new(ObjectKind::Language, U);
    object.set(lang_schema::F_NAME, IrValue::Str("Русский".to_owned()));
    object.set(
        lang_schema::F_SYNONYM,
        IrValue::Localized(vec![("ru".to_owned(), "Русский".to_owned())]),
    );
    object.set(lang_schema::F_COMMENT, IrValue::Str(String::new()));
    object.set(lang_schema::F_LANGUAGE_CODE, IrValue::Str("ru".to_owned()));
    object
}

#[test]
fn common_module_roundtrips_all_header_revisions_through_schema_codec() {
    use ibcmd_format_schema::common_module as cm;

    let schema = ResolvedSchema::resolve(ObjectKind::CommonModule, ProfileId::V8_3_27);
    let resolver = MapResolver::default();
    let headers = [
        format!("{{0,{{0,0,{U}}},\"Модуль\",{{0}},\"\"}}"),
        format!("{{1,{{0,0,{U}}},\"Модуль\",{{0}},\"\",0,1,{P1},3}}"),
        format!("{{2,{{1,0,{U}}},\"Модуль\",{{0}},\"\",0,0,{NIL}}}"),
        format!("{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"\",0,0,{NIL},0}}"),
    ];
    for header in headers {
        let tuple = parse(&format!("{{12,{header},1,1,1,0,0,0,2,1}}"));
        let object = decode_tuple(&tuple, &schema, &resolver).unwrap();
        assert_eq!(object.uuid, U);
        assert_eq!(object.get(cm::F_SERVER), Some(&IrValue::Bool(true)));
        assert_eq!(
            object.get(cm::F_RETURN_VALUES_REUSE),
            Some(&IrValue::Enum(Some("DuringSession".to_owned())))
        );
        let encoded = encode_tuple(&object, &schema, &resolver).unwrap();
        assert_eq!(
            encoded,
            parse(&format!(
                "{{12,{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"\",0,0,{NIL},0}},1,1,1,0,0,0,2,1}}"
            ))
        );
    }
}

#[test]
fn common_module_xml_edt_and_brace_share_one_model() {
    use ibcmd_format_schema::common_module as cm;

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
  <CommonModule uuid="{U}">
    <Properties>
      <Name>Модуль</Name>
      <Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Модуль</v8:content></v8:item></Synonym>
      <Comment>Комментарий</Comment>
      <Global>false</Global>
      <ClientManagedApplication>false</ClientManagedApplication>
      <Server>true</Server>
      <ExternalConnection>false</ExternalConnection>
      <ClientOrdinaryApplication>false</ClientOrdinaryApplication>
      <ServerCall>true</ServerCall>
      <Privileged>true</Privileged>
      <ReturnValuesReuse>DuringRequest</ReturnValuesReuse>
    </Properties>
  </CommonModule>
</MetaDataObject>"#
    );
    let profile = ProfileId::V8_3_27;
    let object = ibcmd_ir::xml_codec::decode_metadata_xml(
        xml.as_bytes(),
        ObjectKind::CommonModule,
        profile,
        true,
    )
    .unwrap();
    assert_eq!(object.uuid, U);
    assert_eq!(object.get(cm::F_SERVER), Some(&IrValue::Bool(true)));
    assert_eq!(object.get(cm::F_PRIVILEGED), Some(&IrValue::Bool(true)));
    assert_eq!(
        object.get(cm::F_RETURN_VALUES_REUSE),
        Some(&IrValue::Enum(Some("DuringRequest".to_owned())))
    );

    let schema = ResolvedSchema::resolve(ObjectKind::CommonModule, profile);
    let resolver = MapResolver::default();
    let tuple = encode_tuple(&object, &schema, &resolver).unwrap();
    let from_brace = decode_tuple(&tuple, &schema, &resolver).unwrap();
    assert_eq!(from_brace.fields, object.fields);
    assert_eq!(from_brace.uuid, object.uuid);

    let edt = ibcmd_ir::edt_codec::encode_edt_mdo(&object, profile).unwrap();
    assert!(edt.contains("<server>true</server>"));
    assert!(edt.contains("<serverCall>true</serverCall>"));
    assert!(edt.contains("<privileged>true</privileged>"));
    assert!(edt.contains("<returnValuesReuse>DuringRequest</returnValuesReuse>"));
    let from_edt =
        ibcmd_ir::edt_codec::decode_edt_mdo(edt.as_bytes(), ObjectKind::CommonModule, profile)
            .unwrap();
    assert_eq!(from_edt.get(cm::F_SERVER), object.get(cm::F_SERVER));
    assert_eq!(from_edt.get(cm::F_PRIVILEGED), object.get(cm::F_PRIVILEGED));
    assert_eq!(
        from_edt.get(cm::F_RETURN_VALUES_REUSE),
        object.get(cm::F_RETURN_VALUES_REUSE)
    );
    assert_eq!(from_edt.uuid, object.uuid);
}

#[test]
fn common_module_adopted_header_state_survives_tuple_roundtrip() {
    let schema = ResolvedSchema::resolve(ObjectKind::CommonModule, ProfileId::V8_3_27);
    let resolver = MapResolver::default();
    let tuple = parse(&format!(
        "{{12,{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"\",1,1,{P1},2,{BASE},1,{P2},3,{{\"Pattern\"}}}},0,0,0,0,0,0,0,0}}"
    ));
    let object = decode_tuple(&tuple, &schema, &resolver).unwrap();
    let header = object.header.as_ref().expect("canonical header");
    assert_eq!(header.belonging, ObjectBelonging::Adopted);
    assert_eq!(header.extended_configuration_object.as_deref(), Some(BASE));
    assert_eq!(
        header.property_states,
        vec![(P1.to_owned(), PropertyState::Recorded)]
    );
    assert_eq!(header.added_values.len(), 1);
    let encoded = encode_tuple(&object, &schema, &resolver).unwrap();
    assert_eq!(encoded, tuple);
}

const COMMON_MODULE_XML_2_20: &[u8] = include_bytes!("golden/common_module_2_20.xml");
const COMMON_MODULE_XML_2_21: &[u8] = include_bytes!("golden/common_module_2_21.xml");
const COMMON_MODULE_MDO: &[u8] = include_bytes!("golden/common_module.mdo");

fn decode_common_module_golden() -> IrObject {
    ibcmd_ir::xml_codec::decode_metadata_xml(
        COMMON_MODULE_XML_2_20,
        ObjectKind::CommonModule,
        ProfileId::V8_3_27,
        true,
    )
    .expect("decode golden CommonModule XML 2.20")
}

#[test]
fn common_module_xml_2_20_and_2_21_match_golden_bytes() {
    use ibcmd_format_schema::common_module as cm;

    let object = decode_common_module_golden();
    assert_eq!(object.uuid, U);
    assert_eq!(object.get(cm::F_GLOBAL), Some(&IrValue::Bool(true)));
    assert_eq!(
        object.get(cm::F_CLIENT_MANAGED_APPLICATION),
        Some(&IrValue::Bool(false))
    );
    assert_eq!(object.get(cm::F_SERVER), Some(&IrValue::Bool(true)));
    assert_eq!(
        object.get(cm::F_EXTERNAL_CONNECTION),
        Some(&IrValue::Bool(false))
    );
    assert_eq!(
        object.get(cm::F_CLIENT_ORDINARY_APPLICATION),
        Some(&IrValue::Bool(true))
    );
    assert_eq!(object.get(cm::F_SERVER_CALL), Some(&IrValue::Bool(true)));
    assert_eq!(object.get(cm::F_PRIVILEGED), Some(&IrValue::Bool(true)));
    assert_eq!(
        object.get(cm::F_RETURN_VALUES_REUSE),
        Some(&IrValue::Enum(Some("DuringRequest".to_owned())))
    );

    assert_eq!(
        ibcmd_ir::xml_codec::encode_metadata_xml(&object, ProfileId::V8_3_27)
            .unwrap()
            .as_bytes(),
        COMMON_MODULE_XML_2_20
    );
    assert_eq!(
        ibcmd_ir::xml_codec::encode_metadata_xml(&object, ProfileId::V8_5_1)
            .unwrap()
            .as_bytes(),
        COMMON_MODULE_XML_2_21
    );

    let from_221 = ibcmd_ir::xml_codec::decode_metadata_xml(
        COMMON_MODULE_XML_2_21,
        ObjectKind::CommonModule,
        ProfileId::V8_5_1,
        true,
    )
    .expect("decode golden CommonModule XML 2.21");
    assert_eq!(from_221.uuid, object.uuid);
    for id in [
        F_NAME,
        F_SYNONYM,
        F_COMMENT,
        cm::F_GLOBAL,
        cm::F_CLIENT_MANAGED_APPLICATION,
        cm::F_SERVER,
        cm::F_EXTERNAL_CONNECTION,
        cm::F_CLIENT_ORDINARY_APPLICATION,
        cm::F_SERVER_CALL,
        cm::F_PRIVILEGED,
        cm::F_RETURN_VALUES_REUSE,
    ] {
        assert_eq!(from_221.get(id), object.get(id), "field {}", id.0);
    }

    for target in [WriteTarget::V3, WriteTarget::V4] {
        assert_eq!(
            ibcmd_ir::xml_codec::encode_metadata_xml_to(&object, ProfileId::V8_3_27, target)
                .unwrap()
                .as_bytes(),
            COMMON_MODULE_XML_2_20
        );
        assert_eq!(
            ibcmd_ir::xml_codec::encode_metadata_xml_to(&object, ProfileId::V8_5_1, target)
                .unwrap()
                .as_bytes(),
            COMMON_MODULE_XML_2_21
        );
    }
}

#[test]
fn common_module_edt_mdo_matches_golden_and_roundtrips() {
    use ibcmd_format_schema::common_module as cm;

    let object = decode_common_module_golden();
    let mdo = ibcmd_ir::edt_codec::encode_edt_mdo(&object, ProfileId::V8_3_27).unwrap();
    assert_eq!(mdo.as_bytes(), COMMON_MODULE_MDO);
    for target in [WriteTarget::V3, WriteTarget::V4] {
        assert_eq!(
            ibcmd_ir::edt_codec::encode_edt_mdo_to(&object, ProfileId::V8_3_27, target)
                .unwrap()
                .as_bytes(),
            COMMON_MODULE_MDO
        );
    }

    let decoded = ibcmd_ir::edt_codec::decode_edt_mdo(
        COMMON_MODULE_MDO,
        ObjectKind::CommonModule,
        ProfileId::V8_3_27,
    )
    .unwrap();
    assert_eq!(decoded.uuid, object.uuid);
    assert_eq!(
        decoded.header.as_ref().map(|h| &h.uuid),
        object.header.as_ref().map(|h| &h.uuid)
    );
    for id in [
        F_NAME,
        F_SYNONYM,
        F_COMMENT,
        cm::F_GLOBAL,
        cm::F_CLIENT_MANAGED_APPLICATION,
        cm::F_SERVER,
        cm::F_EXTERNAL_CONNECTION,
        cm::F_CLIENT_ORDINARY_APPLICATION,
        cm::F_SERVER_CALL,
        cm::F_PRIVILEGED,
        cm::F_RETURN_VALUES_REUSE,
    ] {
        assert_eq!(decoded.get(id), object.get(id), "field {}", id.0);
    }
}

#[test]
fn common_module_all_boolean_and_reuse_combinations_roundtrip() {
    use ibcmd_format_schema::common_module as cm;

    let schema = ResolvedSchema::resolve(ObjectKind::CommonModule, ProfileId::V8_3_27);
    let resolver = MapResolver::default();
    let bool_fields = [
        cm::F_GLOBAL,
        cm::F_CLIENT_MANAGED_APPLICATION,
        cm::F_SERVER,
        cm::F_EXTERNAL_CONNECTION,
        cm::F_CLIENT_ORDINARY_APPLICATION,
        cm::F_SERVER_CALL,
        cm::F_PRIVILEGED,
    ];
    let reuses = [
        (Some("DontUse"), "0"),
        (Some("DuringRequest"), "1"),
        (Some("DuringSession"), "2"),
    ];
    for mask in 0u8..(1 << bool_fields.len()) {
        for (reuse, brace_code) in reuses {
            let mut object = IrObject::new(ObjectKind::CommonModule, U);
            object.set(F_NAME, IrValue::Str("Модуль".to_owned()));
            object.set(F_SYNONYM, IrValue::Localized(vec![]));
            object.set(F_COMMENT, IrValue::Str("Комментарий".to_owned()));
            for (bit, id) in bool_fields.iter().enumerate() {
                object.set(*id, IrValue::Bool(mask & (1 << bit) != 0));
            }
            object.set(
                cm::F_RETURN_VALUES_REUSE,
                IrValue::Enum(reuse.map(str::to_owned)),
            );

            let tuple = encode_tuple(&object, &schema, &resolver).unwrap();
            // Wire order after the header: ordinary, server, external,
            // privileged, global, managed, reuse, server_call.
            let expected = parse(&format!(
                "{{12,{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"Комментарий\",0,0,{NIL},0}},{},{},{},{},{},{},{},{}}}",
                usize::from(mask & 16 != 0), // ordinary
                usize::from(mask & 4 != 0),  // server
                usize::from(mask & 8 != 0),  // external
                usize::from(mask & 64 != 0), // privileged
                usize::from(mask & 1 != 0),  // global
                usize::from(mask & 2 != 0),  // managed
                brace_code,
                usize::from(mask & 32 != 0), // server_call
            ));
            assert_eq!(tuple, expected, "brace mask={mask} reuse={reuse:?}");

            let decoded = decode_tuple(&tuple, &schema, &resolver).unwrap();
            for id in bool_fields.iter().chain([&cm::F_RETURN_VALUES_REUSE]) {
                assert_eq!(decoded.get(*id), object.get(*id), "brace field {}", id.0);
            }

            let xml =
                ibcmd_ir::xml_codec::encode_metadata_xml(&object, ProfileId::V8_3_27).unwrap();
            let from_xml = ibcmd_ir::xml_codec::decode_metadata_xml(
                xml.as_bytes(),
                ObjectKind::CommonModule,
                ProfileId::V8_3_27,
                true,
            )
            .unwrap();
            for id in bool_fields.iter().chain([&cm::F_RETURN_VALUES_REUSE]) {
                assert_eq!(from_xml.get(*id), object.get(*id), "XML field {}", id.0);
            }

            let mdo = ibcmd_ir::edt_codec::encode_edt_mdo(&object, ProfileId::V8_3_27).unwrap();
            let from_edt = ibcmd_ir::edt_codec::decode_edt_mdo(
                mdo.as_bytes(),
                ObjectKind::CommonModule,
                ProfileId::V8_3_27,
            )
            .unwrap();
            for id in bool_fields.iter().chain([&cm::F_RETURN_VALUES_REUSE]) {
                assert_eq!(from_edt.get(*id), object.get(*id), "EDT field {}", id.0);
            }
        }
    }
}

#[test]
fn common_module_invalid_xml_and_tuple_fail_closed() {
    let xml = std::str::from_utf8(COMMON_MODULE_XML_2_20).unwrap();
    let bad_enum = xml.replace("DuringRequest", "UnexpectedReuse");
    assert!(
        ibcmd_ir::xml_codec::decode_metadata_xml(
            bad_enum.as_bytes(),
            ObjectKind::CommonModule,
            ProfileId::V8_3_27,
            true,
        )
        .is_err()
    );

    let extra_property = xml.replace(
        "</Properties>",
        "<UnknownProperty>true</UnknownProperty></Properties>",
    );
    assert!(
        ibcmd_ir::xml_codec::decode_metadata_xml(
            extra_property.as_bytes(),
            ObjectKind::CommonModule,
            ProfileId::V8_3_27,
            true,
        )
        .is_err()
    );

    let schema = ResolvedSchema::resolve(ObjectKind::CommonModule, ProfileId::V8_3_27);
    let resolver = MapResolver::default();
    let wrong_revision = parse(&format!(
        "{{13,{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"\",0,0,{NIL},0}},0,1,0,1,0,0,0,0}}"
    ));
    assert!(decode_tuple(&wrong_revision, &schema, &resolver).is_err());

    let extra_field = parse(&format!(
        "{{12,{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"\",0,0,{NIL},0}},0,1,0,1,0,0,0,0,0}}"
    ));
    assert!(decode_tuple(&extra_field, &schema, &resolver).is_err());

    let bad_server_call = parse(&format!(
        "{{12,{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"\",0,0,{NIL},0}},0,1,0,1,0,0,0,9}}"
    ));
    use ibcmd_ir::InvalidWireValue;
    assert!(
        decode_tuple(&bad_server_call, &schema, &resolver)
            .unwrap_err()
            .is::<InvalidWireValue>()
    );
    let invalid_reuse = parse(&format!(
        "{{12,{{3,{{1,0,{U}}},\"Модуль\",{{0}},\"\",0,0,{NIL},0}},0,1,0,1,0,0,99,0}}"
    ));
    let error = decode_tuple(&invalid_reuse, &schema, &resolver).unwrap_err();
    assert!(matches!(
        error.downcast_ref::<InvalidWireValue>(),
        Some(InvalidWireValue::Enumeration(99))
    ));
    assert!(
        !decode_tuple(&wrong_revision, &schema, &resolver)
            .unwrap_err()
            .is::<InvalidWireValue>()
    );
}

#[test]
fn style_standard_row_roundtrips_and_uses_single_field_source() {
    use ibcmd_format_schema::md_object::STYLE_BASE;
    use ibcmd_ir::brace_codec::{decode_style_row, encode_style_row};

    assert!(STYLE_BASE.fields.is_empty());
    let resolver = MapResolver::default();
    let row = parse(&format!(
        "{{1,{{3,{{3,{{1,0,{U}}},\"Стиль\",{{1,\"ru\",\"Стиль\"}},\"Комментарий\",0,0,{NIL},0}}}},0}}"
    ));
    let decoded = decode_style_row(&row, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(decoded.kind, ObjectKind::Style);
    assert_eq!(decoded.uuid, U);
    assert_eq!(decoded.get(F_NAME), Some(&IrValue::Str("Стиль".to_owned())));
    assert_eq!(
        decoded.get(F_COMMENT),
        Some(&IrValue::Str("Комментарий".to_owned()))
    );
    let encoded = encode_style_row(&decoded, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(encoded, row);
}

#[test]
fn adopted_xml_orders_object_belonging_before_name_while_edt_keeps_xcore_order() {
    use ibcmd_format_schema::md_object::{F_EXTENDED_OBJECT, F_OBJECT_BELONGING};

    let mut style = IrObject::new(ObjectKind::Style, U);
    style.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".to_owned()));
    style.set(F_NAME, IrValue::Str("Стиль".to_owned()));
    style.set(F_SYNONYM, IrValue::Localized(vec![]));
    style.set(F_COMMENT, IrValue::Str(String::new()));
    style.set(F_EXTENDED_OBJECT, IrValue::Uuid(BASE.to_owned()));

    let xml = ibcmd_ir::xml_codec::encode_metadata_xml(&style, ProfileId::V8_3_27).unwrap();
    let belonging_pos = xml
        .find("<ObjectBelonging>Adopted</ObjectBelonging>")
        .expect("ObjectBelonging in XML");
    let name_pos = xml.find("<Name>Стиль</Name>").expect("Name in XML");
    let comment_pos = xml.find("<Comment/>").expect("Comment in XML");
    let extended_pos = xml
        .find(&format!(
            "<ExtendedConfigurationObject>{BASE}</ExtendedConfigurationObject>"
        ))
        .expect("ExtendedConfigurationObject in XML");
    assert!(
        belonging_pos < name_pos && name_pos < comment_pos && comment_pos < extended_pos,
        "Designer XML must emit ObjectBelonging before Name and ExtendedConfigurationObject after Comment:\n{xml}"
    );

    let mdo = ibcmd_ir::edt_codec::encode_edt_mdo(&style, ProfileId::V8_3_27).unwrap();
    let edt_name_pos = mdo.find("<name>Стиль</name>").expect("name in MDO");
    let edt_belonging_pos = mdo
        .find("<objectBelonging>Adopted</objectBelonging>")
        .expect("objectBelonging in MDO");
    let edt_extended_pos = mdo
        .find(&format!(
            "<extendedConfigurationObject>{BASE}</extendedConfigurationObject>"
        ))
        .expect("extendedConfigurationObject in MDO");
    assert!(
        edt_name_pos < edt_belonging_pos && edt_belonging_pos < edt_extended_pos,
        "EDT .mdo must preserve MdClass.xcore order:\n{mdo}"
    );
}

#[test]
fn property_ids_resolve_inherited_and_own_fields_case_insensitively() {
    use ibcmd_format_schema::{
        command_group as cg, common_command as cmd, common_module as cm, md_object as md,
    };

    let cm_schema = ResolvedSchema::resolve_cached(ObjectKind::CommonModule, ProfileId::V8_3_27);
    assert_eq!(
        cm_schema
            .field_by_property_id("CF4ABEA2-37B2-11D4-940F-008048DA11F9")
            .map(|f| f.id),
        Some(md::F_NAME)
    );
    assert_eq!(
        cm_schema
            .field_by_property_id("6275a02e-96f0-4347-975a-2d661e6a0675")
            .map(|f| f.id),
        Some(cm::F_SERVER)
    );

    let cmd_schema = ResolvedSchema::resolve_cached(ObjectKind::CommonCommand, ProfileId::V8_3_27);
    assert_eq!(
        cmd_schema
            .field_by_property_id("7d14f63a-87e8-4188-a28b-02da93f6bcbd")
            .map(|f| f.id),
        Some(cmd::F_COMMAND_PARAMETER_TYPE)
    );
    assert_eq!(
        cmd_schema
            .field_by_property_id("4994a976-b6d8-4efa-9484-2891e0d31f80")
            .map(|f| f.id),
        Some(cmd::F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR)
    );

    let cg_schema = ResolvedSchema::resolve_cached(ObjectKind::CommandGroup, ProfileId::V8_3_27);
    assert_eq!(
        cg_schema
            .field_by_property_id("a6284a90-aa5c-4d44-80e6-b7d30b01ae78")
            .map(|f| f.id),
        Some(cg::F_CATEGORY)
    );
}

#[test]
fn common_module_presence_survives_read_until_projection() {
    use ibcmd_format_schema::common_module::{F_CLIENT_ORDINARY_APPLICATION as CLIENT, F_SERVER};
    use ibcmd_ir::edt_codec::{decode_edt_mdo, encode_edt_mdo};
    use ibcmd_ir::xml_codec::{decode_metadata_xml, encode_metadata_xml};

    let resolver = MapResolver::default();
    let kind = ObjectKind::CommonModule;
    for (profile, full) in [
        (ProfileId::V8_3_27, COMMON_MODULE_XML_2_20),
        (ProfileId::V8_5_1, COMMON_MODULE_XML_2_21),
    ] {
        let schema = ResolvedSchema::resolve_cached(kind, profile);
        for server in [true, false] {
            let full = std::str::from_utf8(full).unwrap().replace(
                "<Server>true</Server>",
                &format!("<Server>{server}</Server>"),
            );
            let short = format!(
                r#"<MetaDataObject><CommonModule uuid="{U}"><Properties><Name>Short</Name><Synonym/><Comment/><Server>{server}</Server><ClientOrdinaryApplication>true</ClientOrdinaryApplication></Properties></CommonModule></MetaDataObject>"#
            );
            for xml in [full, short] {
                let module = decode_metadata_xml(xml.as_bytes(), kind, profile, true).unwrap();
                let mut edt = encode_edt_mdo(&module, profile).unwrap();
                if !server {
                    // Hold Server explicit on both inputs despite EDT compaction.
                    edt = edt.replace(
                        "<clientOrdinaryApplication>",
                        "<server>false</server><clientOrdinaryApplication>",
                    );
                }
                for flag in [Some(true), Some(false), None] {
                    let edit = |source: &str, tag: &str| {
                        source.replace(
                            &format!("<{tag}>true</{tag}>"),
                            &flag
                                .map(|v| format!("<{tag}>{v}</{tag}>"))
                                .unwrap_or_default(),
                        )
                    };
                    let xml = edit(&xml, "ClientOrdinaryApplication");
                    let edt = edit(&edt, "clientOrdinaryApplication");
                    let from_xml =
                        decode_metadata_xml(xml.as_bytes(), kind, profile, true).unwrap();
                    let from_edt =
                        ibcmd_ir::edt_codec::decode_common_module_input(edt.as_bytes(), profile)
                            .unwrap();
                    let model = decode_edt_mdo(edt.as_bytes(), kind, profile).unwrap();
                    assert_eq!(
                        model.get(CLIENT),
                        Some(&IrValue::Bool(flag.unwrap_or(false)))
                    );
                    for input in [from_xml, from_edt] {
                        assert_eq!(input.get(CLIENT), flag.map(IrValue::Bool).as_ref());
                        assert_eq!(input.get(F_SERVER), Some(&IrValue::Bool(server)));
                        let effective = flag.unwrap_or(false);
                        let tuple = encode_tuple(&input, schema, &resolver).unwrap();
                        let stored = decode_tuple(&tuple, schema, &resolver).unwrap();
                        assert_eq!(stored.get(CLIENT), Some(&IrValue::Bool(effective)));
                        for object in [&input, &stored] {
                            let out = encode_metadata_xml(object, profile).unwrap();
                            assert!(out.contains(&format!(
                                "<ClientOrdinaryApplication>{effective}</ClientOrdinaryApplication>"
                            )));
                            let mdo = encode_edt_mdo(object, profile).unwrap();
                            assert_eq!(mdo.contains("<clientOrdinaryApplication>"), effective);
                        }
                        assert_eq!(input.get(CLIENT), flag.map(IrValue::Bool).as_ref());
                    }
                }
            }
        }
    }
}
