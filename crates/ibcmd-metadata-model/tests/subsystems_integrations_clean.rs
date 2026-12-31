//! Clean-room regression and 3-way round-trip suite (`Brace <-> Designer XML <-> EDT .mdo`)
//! for `Subsystem` and all 7 integration metadata families migrated to unified
//! `ClassSchema` + `ibcmd-ir` (Refs #1349).

use std::path::Path;

use ibcmd_format_schema::md_object::{
    F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING, F_SYNONYM, MdClass, class_schema,
};
use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema, bot, http_service, integration_service, subsystem,
    web_service, websocket_client, ws_reference, xdto_package,
};
use ibcmd_ir::brace_codec::{
    decode_bot_row, decode_http_service_row, decode_integration_service_row, decode_subsystem_row,
    decode_web_service_row, decode_websocket_client_row, decode_ws_reference_row,
    decode_xdto_package_row, encode_bot_row, encode_constant_row, encode_http_service_row,
    encode_integration_service_row, encode_subsystem_row, encode_web_service_row,
    encode_websocket_client_row, encode_ws_reference_row, encode_xdto_package_row,
};
use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
use ibcmd_ir::ir::{
    ChoiceParameterIr, GeneratedTypeIr, IrObject, IrValue, MapResolver, PictureIr, TypedValueIr,
    XdtoPackageRef,
};
use ibcmd_ir::si_project::project_subsystem_si;
use ibcmd_ir::xml_codec::{decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver};
use ibcmd_metadata_model::metadata_model::brace::{parse_row, serialize_row};
use ibcmd_metadata_model::metadata_model::export::{
    DeferredDescriptor, ExportContext, NameIndex, NamePass, export_descriptor, object_names,
    owned_object_names,
};
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor};
use ibcmd_restructure::brace::Brace;

fn round_trip_xml_brace_edt(
    kind: ObjectKind,
    profile: ProfileId,
    xml: &str,
    resolver: &MapResolver,
    decode_row: fn(
        &ibcmd_restructure::brace::Brace,
        ProfileId,
        &dyn ibcmd_ir::RefResolver,
    ) -> anyhow::Result<IrObject>,
    encode_row: fn(
        &IrObject,
        ProfileId,
        &dyn ibcmd_ir::RefResolver,
    ) -> anyhow::Result<ibcmd_restructure::brace::Brace>,
) -> (IrObject, ibcmd_restructure::brace::Brace, String) {
    let from_xml = decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, resolver)
        .expect("decode Designer XML");
    let row = encode_row(&from_xml, profile, resolver).expect("encode Brace row");
    if matches!(kind, ObjectKind::WebService | ObjectKind::Bot) {
        let empty = MapResolver::default();
        let stored = decode_row(&row, profile, &empty).unwrap();
        assert_eq!(encode_row(&stored, profile, &empty).unwrap(), row);
    }
    let from_brace = decode_row(&row, profile, resolver).expect("decode Brace row");
    assert_eq!(from_brace.uuid, from_xml.uuid);
    assert_eq!(from_brace.fields, from_xml.fields);
    assert_eq!(from_brace.generated_types, from_xml.generated_types);
    assert_eq!(from_brace.child_names, from_xml.child_names);
    assert_eq!(from_brace.children.len(), from_xml.children.len());

    let re_xml = encode_metadata_xml_with_resolver(&from_brace, profile, resolver)
        .expect("re-encode Designer XML");
    assert_eq!(re_xml, xml);

    let mdo =
        encode_edt_mdo_with_resolver(&from_brace, profile, resolver).expect("encode EDT .mdo");
    let from_edt = decode_edt_mdo_with_resolver(mdo.as_bytes(), kind, profile, resolver)
        .expect("decode EDT .mdo");
    assert_eq!(from_edt.uuid, from_brace.uuid);
    let mut edt_fields = from_edt.fields.clone();
    assert_eq!(
        edt_fields.remove(&F_OBJECT_BELONGING),
        Some(IrValue::Str("Native".to_owned()))
    );
    assert_eq!(edt_fields, from_brace.fields);
    assert_eq!(from_edt.generated_types, from_brace.generated_types);
    assert_eq!(from_edt.child_names, from_brace.child_names);

    let xml_from_edt = encode_metadata_xml_with_resolver(&from_edt, profile, resolver)
        .expect("Designer XML from EDT IR");
    assert_eq!(xml_from_edt, xml);

    (from_brace, row, mdo)
}

#[test]
fn all_migrated_classes_inherit_md_object_and_expose_property_ids() {
    let cases = [
        (
            ObjectKind::Subsystem,
            MdClass::Subsystem,
            subsystem::BASE.fields.len(),
            vec![
                (
                    subsystem::F_INCLUDE_HELP_IN_CONTENTS,
                    "1f2b167a-25fe-4f47-8710-933567dfa7d9",
                ),
                (
                    subsystem::F_INCLUDE_IN_COMMAND_INTERFACE,
                    "5e3f7fa0-5dd7-4f18-aca7-7132bab274ed",
                ),
                (
                    subsystem::F_USE_ONE_COMMAND,
                    "0e30a46e-01c4-4fb7-876d-41c1ddf36b66",
                ),
                (
                    subsystem::F_EXPLANATION,
                    "719346a1-02d5-4311-a141-4d22470a7ac3",
                ),
                (subsystem::F_PICTURE, "58e51e5d-aee0-41ea-89c0-b0962a74d237"),
                (subsystem::F_CONTENT, "c6690627-40cf-4741-8719-4e7feb832b84"),
            ],
        ),
        (
            ObjectKind::XDTOPackage,
            MdClass::XDTOPackage,
            xdto_package::BASE.fields.len(),
            vec![(
                xdto_package::F_NAMESPACE,
                "c8a6c337-57d5-479f-84c5-76c73e6761ee",
            )],
        ),
        (
            ObjectKind::WebService,
            MdClass::WebService,
            web_service::BASE.fields.len(),
            vec![
                (
                    web_service::F_NAMESPACE,
                    "c8a6c337-57d5-479f-84c5-76c73e6761ee",
                ),
                (
                    web_service::F_XDTO_PACKAGES,
                    "804f486d-b754-4e21-8afa-0b0bf51098f5",
                ),
                (
                    web_service::F_DESCRIPTOR_FILE_NAME,
                    "2d15f3d3-9c28-4a47-8d76-2ca859b04f54",
                ),
                (
                    web_service::F_REUSE_SESSIONS,
                    "e1d1cc9f-5e20-4065-9205-c502efb5f8ec",
                ),
                (
                    web_service::F_SESSION_MAX_AGE,
                    "d58dbde9-0ae8-406f-a288-13c7a5670dd6",
                ),
            ],
        ),
        (
            ObjectKind::WebServiceOperation,
            MdClass::WebServiceOperation,
            web_service::OPERATION_BASE.fields.len(),
            vec![
                (
                    web_service::F_OP_RETURNING_VALUE_TYPE,
                    "4f239ce7-e38f-4ee4-95bc-8a48f81eae85",
                ),
                (
                    web_service::F_OP_NILLABLE,
                    "924dfdc9-b8da-4b1f-a631-57a8a6c05e65",
                ),
                (
                    web_service::F_OP_TRANSACTIONED,
                    "b9460636-d17c-437e-b82a-e56c91a302bc",
                ),
                (
                    web_service::F_OP_PROCEDURE_NAME,
                    "35c0830c-c0cc-462a-ab18-9ddc77f18703",
                ),
                (
                    web_service::F_OP_DATA_LOCK_CONTROL_MODE,
                    "09c14dad-bd23-4d30-9c09-20ca3e5cd9f0",
                ),
            ],
        ),
        (
            ObjectKind::WebServiceParameter,
            MdClass::WebServiceParameter,
            web_service::PARAMETER_BASE.fields.len(),
            vec![
                (
                    web_service::F_PARAM_VALUE_TYPE,
                    "2690bd62-1aef-4aed-ae0f-6b399f4a119c",
                ),
                (
                    web_service::F_PARAM_NILLABLE,
                    "924dfdc9-b8da-4b1f-a631-57a8a6c05e65",
                ),
                (
                    web_service::F_PARAM_TRANSFER_DIRECTION,
                    "be1baeb7-4753-4fb7-94eb-f18117735764",
                ),
            ],
        ),
        (
            ObjectKind::HTTPService,
            MdClass::HTTPService,
            http_service::BASE.fields.len(),
            vec![
                (
                    http_service::F_ROOT_URL,
                    "4ffaf6d7-3efc-4211-aa30-f0a301ce1032",
                ),
                (
                    http_service::F_REUSE_SESSIONS,
                    "e1d1cc9f-5e20-4065-9205-c502efb5f8ec",
                ),
                (
                    http_service::F_SESSION_MAX_AGE,
                    "d58dbde9-0ae8-406f-a288-13c7a5670dd6",
                ),
            ],
        ),
        (
            ObjectKind::URLTemplate,
            MdClass::URLTemplate,
            http_service::URL_TEMPLATE_BASE.fields.len(),
            vec![(
                http_service::F_TEMPLATE,
                "f6d1e9d1-96c6-400e-8d19-1f291c7c0d2f",
            )],
        ),
        (
            ObjectKind::HTTPServiceMethod,
            MdClass::HTTPServiceMethod,
            http_service::METHOD_BASE.fields.len(),
            vec![
                (
                    http_service::F_HTTP_METHOD,
                    "45489a64-d58a-4697-b850-8ad18b9bf83a",
                ),
                (
                    http_service::F_HANDLER,
                    "550dafce-92ea-4a3f-9cf9-2382a8c5fc55",
                ),
            ],
        ),
        (
            ObjectKind::WSReference,
            MdClass::WSReference,
            ws_reference::BASE.fields.len(),
            vec![(
                ws_reference::F_LOCATION_URL,
                "ee439090-8334-44a0-8269-28a0d1f02071",
            )],
        ),
        (
            ObjectKind::IntegrationService,
            MdClass::IntegrationService,
            integration_service::BASE.fields.len(),
            vec![(
                integration_service::F_EXTERNAL_INTEGRATION_SERVICE_ADDRESS,
                "e900510e-70d1-4b2f-85ef-e8fe1e37f497",
            )],
        ),
        (
            ObjectKind::IntegrationServiceChannel,
            MdClass::IntegrationServiceChannel,
            integration_service::CHANNEL_BASE.fields.len(),
            vec![
                (
                    integration_service::F_CHANNEL_EXTERNAL_NAME,
                    "41046bf7-ae10-490c-9f4a-5c1ffe33f40a",
                ),
                (
                    integration_service::F_CHANNEL_MESSAGE_DIRECTION,
                    "9356cb0f-d2e1-4a45-b438-37c76de00e23",
                ),
                (
                    integration_service::F_CHANNEL_RECEIVE_MESSAGE_PROCESSING,
                    "8a054f40-1922-4331-9c14-8dfc07f2e860",
                ),
                (
                    integration_service::F_CHANNEL_TRANSACTIONED,
                    "b9460636-d17c-437e-b82a-e56c91a302bc",
                ),
            ],
        ),
        (
            ObjectKind::Bot,
            MdClass::Bot,
            bot::BASE.fields.len(),
            vec![
                (bot::F_PREDEFINED, "9b7906a8-cb30-45b1-9fc7-426833c2f3ce"),
                (bot::F_PICTURE, "58e51e5d-aee0-41ea-89c0-b0962a74d237"),
            ],
        ),
        (
            ObjectKind::WebSocketClient,
            MdClass::WebSocketClient,
            websocket_client::BASE.fields.len(),
            vec![
                (
                    websocket_client::F_PREDEFINED,
                    "936dde56-19be-4920-b47c-365b19e54500",
                ),
                (
                    websocket_client::F_AUTO_CONNECT,
                    "88f198f5-2bbe-4383-a95b-77e0ea2c1920",
                ),
                (
                    websocket_client::F_SERVER_URL,
                    "4cdd958b-bdd6-4499-a349-674a5a514c5c",
                ),
                (
                    websocket_client::F_USER,
                    "2fa51bc5-fbd1-4294-baf0-7f5c3ba7ce2f",
                ),
                (
                    websocket_client::F_PASSWORD,
                    "a55d20a7-521a-4809-9aaa-e6af353e746e",
                ),
                (
                    websocket_client::F_HEADERS,
                    "2d94a662-470e-4390-a402-cf93371267df",
                ),
                (
                    websocket_client::F_USE_OS_PROXY,
                    "6b25825a-792a-4378-bbdd-02db80db9bbf",
                ),
                (
                    websocket_client::F_USE_OS_AUTHENTICATION,
                    "fddabaf4-ac47-4492-be60-0410b7580b3b",
                ),
                (
                    websocket_client::F_TIMEOUT,
                    "854859fa-91f9-4b12-805b-6caaf7111a93",
                ),
            ],
        ),
    ];

    for (kind, md_class, base_field_len, own_uuids) in cases {
        let class = class_schema(md_class).expect("ClassSchema registered");
        assert_eq!(class.parents, &[MdClass::MdObject], "{kind:?}");
        assert_eq!(base_field_len, 0, "{kind:?} BASE.fields must be empty");

        let resolved = ResolvedSchema::resolve(kind, ProfileId::V8_3_27);
        assert!(resolved.field(F_NAME).is_some());
        assert!(resolved.field(F_SYNONYM).is_some());
        assert!(resolved.field(F_COMMENT).is_some());
        assert!(resolved.field(F_OBJECT_BELONGING).is_some());
        assert!(resolved.field(F_EXTENDED_OBJECT).is_some());
        for (field_id, prop_uuid) in own_uuids {
            let found = resolved
                .field_by_property_id(prop_uuid)
                .unwrap_or_else(|| panic!("{kind:?} missing property_id {prop_uuid}"));
            assert_eq!(found.id, field_id, "{kind:?}");
        }
    }

    // Verify transient fields carry exact @MdProperty UUIDs too.
    let xdto_cls = class_schema(MdClass::XDTOPackage).unwrap();
    assert!(
        xdto_cls.transient.iter().any(|t| t.edt_tag == "package"
            && t.property_id == Some("2153da00-9515-40fd-b57e-39adf28c839f"))
    );
    let sub_cls = class_schema(MdClass::Subsystem).unwrap();
    assert!(
        sub_cls
            .transient
            .iter()
            .any(|t| t.edt_tag == "commandInterface"
                && t.property_id == Some("7f676314-716a-4d54-8335-a71a3857b21c"))
    );
}

#[test]
fn subsystem_historical_revisions_nested_hierarchy_and_si_projection() {
    let root_id = "11111111-1111-4111-8111-111111111101";
    let branch_id = "11111111-1111-4111-8111-111111111102";
    let leaf_id = "11111111-1111-4111-8111-111111111103";
    let cat_id = "11111111-1111-4111-8111-111111111104";
    let pic_id = "11111111-1111-4111-8111-111111111105";

    let mut resolver = MapResolver::default();
    resolver.insert("Subsystem.OpsRoot", root_id);
    resolver.insert("Subsystem.OpsRoot.Subsystem.OpsBranch", branch_id);
    resolver.insert(
        "Subsystem.OpsRoot.Subsystem.OpsBranch.Subsystem.OpsLeaf",
        leaf_id,
    );
    resolver.insert("Catalog.SyntheticItems", cat_id);
    resolver.insert("CommonPicture.OpsIcon", pic_id);

    // 1. Historical rev 20 (8 members), rev 21 (8 members), rev 21 (9 members with UseOneCommand=1), rev 22 (9 members)
    // plus rev 3 historical Picture and V0/V1/V2/V3 headers.
    let sub_col = ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID;
    let dtr = ibcmd_format_schema::DESIGN_TIME_REFERENCE_CLASS_ID;
    let v0_hdr = format!("{{0,{{0,0,{branch_id}}},\"OpsBranch\",{{1,\"en\",\"Branch\"}},\"\"}}");
    let v3_hdr = format!(
        "{{3,{{1,0,{branch_id}}},\"OpsBranch\",{{1,\"en\",\"Branch\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}"
    );
    let pic_v3 = format!("{{3,1,{{0,{pic_id}}},\"\",-1,-1,0,0}}");
    let content = format!("{{0,1,{{\"#\",{dtr},{{1,{cat_id}}}}}}}");

    let rev20 = parse_row(
        format!("{{1,{{20,{v0_hdr},1,{{0,0}},1,{pic_v3},{{1,\"en\",\"Help note\"}},{content}}},1,{{{sub_col},1,{leaf_id}}}}}").as_bytes(),
    )
    .unwrap();
    let rev21_8 = parse_row(
        format!("{{1,{{21,{v3_hdr},1,{{0,0}},1,{pic_v3},{{1,\"en\",\"Help note\"}},{content}}},1,{{{sub_col},1,{leaf_id}}}}}").as_bytes(),
    )
    .unwrap();
    let rev21_9 = parse_row(
        format!("{{1,{{21,{v3_hdr},1,{{0,0}},1,{pic_v3},{{1,\"en\",\"Help note\"}},{content},1}},1,{{{sub_col},1,{leaf_id}}}}}").as_bytes(),
    )
    .unwrap();

    for row in [&rev20, &rev21_8] {
        let ir = decode_subsystem_row(row, ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            ir.get(subsystem::F_USE_ONE_COMMAND),
            Some(&IrValue::Bool(false))
        );
        assert_eq!(ir.child_names, vec!["OpsLeaf"]);
        assert_eq!(
            ir.get(subsystem::F_PICTURE),
            Some(&IrValue::Picture(PictureIr::Ref {
                reference: "CommonPicture.OpsIcon".to_owned(),
                load_transparent: false,
                pixel: None,
            }))
        );
    }

    let ir_v21_9 = decode_subsystem_row(&rev21_9, ProfileId::V8_5_1, &resolver).unwrap();
    assert_eq!(
        ir_v21_9.get(subsystem::F_USE_ONE_COMMAND),
        Some(&IrValue::Bool(true))
    );

    // 2. Round-trip multi-level nested subsystem (OpsRoot -> OpsBranch -> OpsLeaf) across XML 2.20, 2.21, Brace, EDT .mdo.
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let xml = encode_metadata_xml_with_resolver(&ir_v21_9, profile, &resolver).unwrap();
        let (decoded, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::Subsystem,
            profile,
            &xml,
            &resolver,
            decode_subsystem_row,
            encode_subsystem_row,
        );
        assert!(mdo.contains("<subsystems>OpsLeaf</subsystems>"));
        assert!(mdo.contains("<useOneCommand>true</useOneCommand>"));
        assert!(mdo.contains("<content>Catalog.SyntheticItems</content>"));

        // Verify .si projection
        let si = project_subsystem_si(&decoded, profile, &resolver).unwrap();
        assert_eq!(si.registry_flags, (1, 1));
        assert!(si.use_one_command);
        assert_eq!(si.content_uuids_reversed, vec![cat_id.to_owned()]);
        assert_eq!(
            si.explanation,
            vec![("en".to_owned(), "Help note".to_owned())]
        );

        // Verify owned_object_names works with empty resolver and keeps children empty.
        let owned = owned_object_names("Subsystem", &row, "Subsystem.OpsRoot").unwrap();
        assert_eq!(owned.full_name, "Subsystem.OpsRoot.Subsystem.OpsBranch");
        assert!(owned.children.is_empty());
        assert!(owned.types.is_empty());
    }
}

#[test]
fn xdto_package_round_trips_xml_brace_and_edt() {
    let resolver = MapResolver::default();
    let mut pkg = IrObject::new(
        ObjectKind::XDTOPackage,
        "22222222-2222-4222-8222-222222222201",
    );
    pkg.set(F_NAME, IrValue::Str("SyntheticPkg".to_owned()))
        .set(
            F_SYNONYM,
            IrValue::Localized(vec![("en".to_owned(), "Synthetic package".to_owned())]),
        )
        .set(F_COMMENT, IrValue::Str("Clean-room XDTO".to_owned()))
        .set(
            xdto_package::F_NAMESPACE,
            IrValue::Str("http://example.invalid/xdto/v1".to_owned()),
        );

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let xml = encode_metadata_xml_with_resolver(&pkg, profile, &resolver).unwrap();
        let (_, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::XDTOPackage,
            profile,
            &xml,
            &resolver,
            decode_xdto_package_row,
            encode_xdto_package_row,
        );
        assert!(mdo.contains("<namespace>http://example.invalid/xdto/v1</namespace>"));
        let names = object_names("XDTOPackage", &row).unwrap();
        assert_eq!(names.full_name, "XDTOPackage.SyntheticPkg");
    }
}

#[test]
fn web_service_rev3_upgrade_and_nested_operations_parameters_round_trip() {
    let ws_id = "33333333-3333-4333-8333-333333333301";
    let op_id = "33333333-3333-4333-8333-333333333302";
    let p1_id = "33333333-3333-4333-8333-333333333303";
    let p2_id = "33333333-3333-4333-8333-333333333304";
    let pkg_id = "33333333-3333-4333-8333-333333333305";

    let mut resolver = MapResolver::default();
    resolver.insert("XDTOPackage.SyntheticPkg", pkg_id);
    let second = "33333333-3333-4333-8333-333333333300";
    resolver.insert("XDTOPackage.Second", second);

    // 1. Historical rev 3 (6 members: omits ReuseSessions and SessionMaxAge).
    let dtr = ibcmd_format_schema::DESIGN_TIME_REFERENCE_CLASS_ID;
    let ops_col = web_service::WEB_OPERATIONS_COLLECTION_ID;
    let rev3 = parse_row(
        format!(
            "{{1,{{3,\"http://example.invalid/ws\",{{3,{{1,0,{ws_id}}},\"OrderGateway\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},{{0,1,{{\"#\",{dtr},{{1,{pkg_id}}}}}}},\"order.1cws\",{{1,\"http://v8.1c.ru/8.1/data/core\"}}}},1,{{{ops_col},0}}}}"
        )
        .as_bytes(),
    )
    .unwrap();
    let from_rev3 = decode_web_service_row(&rev3, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(
        from_rev3.get(web_service::F_REUSE_SESSIONS),
        Some(&IrValue::Enum(Some("DontUse".to_owned())))
    );
    assert_eq!(
        from_rev3.get(web_service::F_SESSION_MAX_AGE),
        Some(&IrValue::UInt(20))
    );

    // 2. Full rev 4 with both XDTOPackage ref + namespace string, Operation -> Parameter (custom d6p1, standard v8, custom d8p1).
    let mut param1 = IrObject::new(ObjectKind::WebServiceParameter, p1_id);
    param1
        .set(F_NAME, IrValue::Str("Payload".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            web_service::F_PARAM_VALUE_TYPE,
            IrValue::XdtoQName {
                namespace: "http://v8.1c.ru/8.1/data/core".to_owned(),
                name: "ValueStorage".to_owned(),
            },
        )
        .set(web_service::F_PARAM_NILLABLE, IrValue::Bool(true))
        .set(
            web_service::F_PARAM_TRANSFER_DIRECTION,
            IrValue::Enum(Some("InOut".to_owned())),
        );

    let mut param2 = IrObject::new(ObjectKind::WebServiceParameter, p2_id);
    param2
        .set(F_NAME, IrValue::Str("Filter".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            web_service::F_PARAM_VALUE_TYPE,
            IrValue::XdtoQName {
                namespace: "http://example.invalid/custom/types".to_owned(),
                name: "FilterSpec".to_owned(),
            },
        )
        .set(web_service::F_PARAM_NILLABLE, IrValue::Bool(false))
        .set(
            web_service::F_PARAM_TRANSFER_DIRECTION,
            IrValue::Enum(Some("Out".to_owned())),
        );

    let mut op = IrObject::new(ObjectKind::WebServiceOperation, op_id);
    op.set(F_NAME, IrValue::Str("SubmitOrder".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            web_service::F_OP_RETURNING_VALUE_TYPE,
            IrValue::XdtoQName {
                namespace: "http://example.invalid/custom/reply".to_owned(),
                name: "Receipt".to_owned(),
            },
        )
        .set(web_service::F_OP_NILLABLE, IrValue::Bool(false))
        .set(web_service::F_OP_TRANSACTIONED, IrValue::Bool(true))
        .set(
            web_service::F_OP_PROCEDURE_NAME,
            IrValue::Str("SubmitOrderHandler".to_owned()),
        )
        .set(
            web_service::F_OP_DATA_LOCK_CONTROL_MODE,
            IrValue::Enum(Some("Managed".to_owned())),
        );
    op.children = vec![param1, param2];

    let mut ws = IrObject::new(ObjectKind::WebService, ws_id);
    ws.set(F_NAME, IrValue::Str("OrderGateway".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            web_service::F_NAMESPACE,
            IrValue::Str("http://example.invalid/ws".to_owned()),
        )
        .set(
            web_service::F_XDTO_PACKAGES,
            IrValue::XdtoPackages(vec![
                XdtoPackageRef::Reference("XDTOPackage.SyntheticPkg".to_owned()),
                XdtoPackageRef::Reference("XDTOPackage.Second".to_owned()),
                XdtoPackageRef::Namespace("http://v8.1c.ru/8.1/data/core".to_owned()),
                XdtoPackageRef::Namespace(pkg_id.to_owned()),
            ]),
        )
        .set(
            web_service::F_DESCRIPTOR_FILE_NAME,
            IrValue::Str("order.1cws".to_owned()),
        )
        .set(
            web_service::F_REUSE_SESSIONS,
            IrValue::Enum(Some("AutoUse".to_owned())),
        )
        .set(web_service::F_SESSION_MAX_AGE, IrValue::UInt(120));
    ws.children = vec![op];

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let xml = encode_metadata_xml_with_resolver(&ws, profile, &resolver).unwrap();
        assert!(xml.contains("xmlns:d6p1=\"http://example.invalid/custom/reply\">d6p1:Receipt"));
        assert!(xml.contains("xmlns:d8p1=\"http://example.invalid/custom/types\">d8p1:FilterSpec"));
        assert!(xml.contains("<XDTOValueType>v8:ValueStorage</XDTOValueType>"));

        let (_, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::WebService,
            profile,
            &xml,
            &resolver,
            decode_web_service_row,
            encode_web_service_row,
        );
        assert!(mdo.contains("xmlns:core=\"http://g5.1c.ru/v8/dt/mcore\""));
        assert!(mdo.contains("xsi:type=\"core:ReferenceValue\""));
        assert!(mdo.contains("xsi:type=\"core:StringValue\""));
        assert!(mdo.contains("<operations uuid=\"33333333-3333-4333-8333-333333333302\">"));
        assert!(mdo.contains("<parameters uuid=\"33333333-3333-4333-8333-333333333303\">"));

        let stored = decode_web_service_row(&row, profile, &MapResolver::default()).unwrap();
        assert_eq!(
            stored.get(web_service::F_XDTO_PACKAGES),
            Some(&IrValue::XdtoPackages(vec![
                XdtoPackageRef::Uuid(pkg_id.into()),
                XdtoPackageRef::Uuid(second.into()),
                XdtoPackageRef::Namespace("http://v8.1c.ru/8.1/data/core".into()),
                XdtoPackageRef::Namespace(pkg_id.into())
            ]))
        );
        let (_, service) =
            ibcmd_metadata_model::metadata_model::export::ServiceDescriptor::prepare(
                web_service::KIND,
                &row,
                profile.xml_version(),
            )
            .unwrap();
        let mut names = NameIndex::default();
        names.add_named_child("CommonModule.Other", second);
        let errors = service.diagnostics(&names, 7);
        use ibcmd_metadata_model::metadata_model::command_references::ReferenceCode;
        assert_eq!(errors.len(), 2);
        assert_eq!(
            (errors[0].target.as_str(), errors[0].code),
            (pkg_id, ReferenceCode::MissingTarget)
        );
        assert_eq!(
            (errors[1].target.as_str(), errors[1].code),
            (second, ReferenceCode::WrongKind)
        );
        assert!(
            errors
                .iter()
                .all(|d| d.row == 7 && d.field == web_service::F_XDTO_PACKAGES && d.owner == ws_id)
        );
        let mut complete = NameIndex::default();
        complete.add_named_child("XDTOPackage.SyntheticPkg", pkg_id);
        complete.add_named_child("XDTOPackage.Second", second);
        assert!(service.diagnostics(&complete, 7).is_empty());
        // Verify object_names collects nested Operation + Parameter without requiring resolver!
        let names = object_names("WebService", &row).unwrap();
        assert_eq!(names.full_name, "WebService.OrderGateway");
        assert!(names.children.contains(&(
            "WebService.OrderGateway.Operation.SubmitOrder".to_owned(),
            op_id.to_owned()
        )));
        assert!(names.children.contains(&(
            "WebService.OrderGateway.Operation.SubmitOrder.Parameter.Payload".to_owned(),
            p1_id.to_owned()
        )));
        assert!(names.children.contains(&(
            "WebService.OrderGateway.Operation.SubmitOrder.Parameter.Filter".to_owned(),
            p2_id.to_owned()
        )));
    }
}

#[test]
fn http_service_templates_and_methods_round_trip() {
    let svc_id = "44444444-4444-4444-8444-444444444401";
    let tpl_id = "44444444-4444-4444-8444-444444444402";
    let m1_id = "44444444-4444-4444-8444-444444444403";
    let m2_id = "44444444-4444-4444-8444-444444444404";

    let mut m1 = IrObject::new(ObjectKind::HTTPServiceMethod, m1_id);
    m1.set(F_NAME, IrValue::Str("GetStatus".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            http_service::F_HTTP_METHOD,
            IrValue::Enum(Some("GET".to_owned())),
        )
        .set(
            http_service::F_HANDLER,
            IrValue::Str("StatusGET".to_owned()),
        );

    let mut m2 = IrObject::new(ObjectKind::HTTPServiceMethod, m2_id);
    m2.set(F_NAME, IrValue::Str("CatchAll".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            http_service::F_HTTP_METHOD,
            IrValue::Enum(Some("Any".to_owned())),
        )
        .set(
            http_service::F_HANDLER,
            IrValue::Str("CatchAllHandler".to_owned()),
        );

    let mut tpl = IrObject::new(ObjectKind::URLTemplate, tpl_id);
    tpl.set(F_NAME, IrValue::Str("Health".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            http_service::F_TEMPLATE,
            IrValue::Str("/health/{id}".to_owned()),
        );
    tpl.children = vec![m1, m2];

    let mut svc = IrObject::new(ObjectKind::HTTPService, svc_id);
    svc.set(F_NAME, IrValue::Str("RestGateway".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(http_service::F_ROOT_URL, IrValue::Str("api/v1".to_owned()))
        .set(
            http_service::F_REUSE_SESSIONS,
            IrValue::Enum(Some("Use".to_owned())),
        )
        .set(http_service::F_SESSION_MAX_AGE, IrValue::UInt(u64::MAX));
    svc.children = vec![tpl];

    let resolver = MapResolver::default();
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let xml = encode_metadata_xml_with_resolver(&svc, profile, &resolver).unwrap();
        let (_, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::HTTPService,
            profile,
            &xml,
            &resolver,
            decode_http_service_row,
            encode_http_service_row,
        );
        assert!(mdo.contains("<rootURL>api/v1</rootURL>"));
        assert!(mdo.contains("<urlTemplates uuid=\"44444444-4444-4444-8444-444444444402\">"));
        assert!(mdo.contains("<httpMethod>Any</httpMethod>"));

        let names = object_names("HTTPService", &row).unwrap();
        assert_eq!(names.full_name, "HTTPService.RestGateway");
        assert!(names.children.contains(&(
            "HTTPService.RestGateway.URLTemplate.Health".to_owned(),
            tpl_id.to_owned()
        )));
        assert!(names.children.contains(&(
            "HTTPService.RestGateway.URLTemplate.Health.Method.GetStatus".to_owned(),
            m1_id.to_owned()
        )));
        assert!(names.children.contains(&(
            "HTTPService.RestGateway.URLTemplate.Health.Method.CatchAll".to_owned(),
            m2_id.to_owned()
        )));
    }
}

#[test]
fn http_service_rev1_projects_default_session_properties() {
    let svc_id = "44444444-4444-4444-8444-444444444411";
    let mut svc = IrObject::new(ObjectKind::HTTPService, svc_id);
    svc.set(F_NAME, IrValue::Str("LegacyGateway".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(http_service::F_ROOT_URL, IrValue::Str("legacy".to_owned()))
        .set(
            http_service::F_REUSE_SESSIONS,
            IrValue::Enum(Some("AutoUse".to_owned())),
        )
        .set(http_service::F_SESSION_MAX_AGE, IrValue::UInt(99));

    let resolver = MapResolver::default();
    let canonical = encode_http_service_row(&svc, ProfileId::V8_3_27, &resolver).unwrap();
    let mut root = canonical.as_list().unwrap().to_vec();
    let payload = root[1].as_list().unwrap();
    root[1] = Brace::List(vec![Brace::num(1), payload[1].clone(), payload[2].clone()]);

    let decoded =
        decode_http_service_row(&Brace::List(root), ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(
        decoded.get(http_service::F_ROOT_URL),
        Some(&IrValue::Str("legacy".to_owned()))
    );
    assert_eq!(
        decoded.get(http_service::F_REUSE_SESSIONS),
        Some(&IrValue::Enum(Some("DontUse".to_owned())))
    );
    assert_eq!(
        decoded.get(http_service::F_SESSION_MAX_AGE),
        Some(&IrValue::UInt(20))
    );
}

#[test]
fn ws_reference_produced_type_and_location_url_round_trip() {
    let ref_id = "55555555-5555-4555-8555-555555555501";
    let type_id = "55555555-5555-4555-8555-555555555502";
    let value_id = "55555555-5555-4555-8555-555555555503";

    let mut obj = IrObject::new(ObjectKind::WSReference, ref_id);
    obj.set_generated_type("Manager", type_id, value_id)
        .set(F_NAME, IrValue::Str("SoapClient".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            ws_reference::F_LOCATION_URL,
            IrValue::Str("https://example.invalid/service?wsdl".to_owned()),
        );

    let resolver = MapResolver::default();
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
        assert!(xml.contains("name=\"WSReferenceManager.SoapClient\" category=\"Manager\""));
        let (_, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::WSReference,
            profile,
            &xml,
            &resolver,
            decode_ws_reference_row,
            encode_ws_reference_row,
        );
        assert!(mdo.contains("<producedTypes>"));
        assert!(mdo.contains(&format!(
            "<managerType typeId=\"{type_id}\" valueTypeId=\"{value_id}\"/>"
        )));

        let names = object_names("WSReference", &row).unwrap();
        assert_eq!(names.full_name, "WSReference.SoapClient");
        assert_eq!(names.types.len(), 1);
        assert_eq!(names.types[0].name, "WSReferenceManager.SoapClient");
        assert_eq!(names.types[0].type_id, type_id);
        assert_eq!(names.types[0].value_id, value_id);
    }
}

#[test]
fn integration_service_and_channels_round_trip_with_produced_types() {
    let svc_id = "66666666-6666-4666-8666-666666666601";
    let svc_tid = "66666666-6666-4666-8666-666666666602";
    let svc_vid = "66666666-6666-4666-8666-666666666603";
    let ch_id = "66666666-6666-4666-8666-666666666604";
    let ch_tid = "66666666-6666-4666-8666-666666666605";
    let ch_vid = "66666666-6666-4666-8666-666666666606";

    let mut ch = IrObject::new(ObjectKind::IntegrationServiceChannel, ch_id);
    ch.set_generated_type("Manager", ch_tid, ch_vid)
        .set(F_NAME, IrValue::Str("InboundEvents".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            integration_service::F_CHANNEL_EXTERNAL_NAME,
            IrValue::Str("bus::events::inbound".to_owned()),
        )
        .set(
            integration_service::F_CHANNEL_MESSAGE_DIRECTION,
            IrValue::Enum(Some("Receive".to_owned())),
        )
        .set(
            integration_service::F_CHANNEL_RECEIVE_MESSAGE_PROCESSING,
            IrValue::Str("OnReceiveEvent".to_owned()),
        )
        .set(
            integration_service::F_CHANNEL_TRANSACTIONED,
            IrValue::Bool(true),
        );

    let mut svc = IrObject::new(ObjectKind::IntegrationService, svc_id);
    svc.set_generated_type("Manager", svc_tid, svc_vid)
        .set(F_NAME, IrValue::Str("BusGateway".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(
            integration_service::F_EXTERNAL_INTEGRATION_SERVICE_ADDRESS,
            IrValue::Str("https://bus.example.invalid/main".to_owned()),
        );
    svc.children = vec![ch];

    let resolver = MapResolver::default();
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let xml = encode_metadata_xml_with_resolver(&svc, profile, &resolver).unwrap();
        assert!(xml.contains("name=\"IntegrationServiceManager.BusGateway\""));
        assert!(xml.contains("name=\"IntegrationServiceChannelManager.BusGateway.InboundEvents\""));

        let (_, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::IntegrationService,
            profile,
            &xml,
            &resolver,
            decode_integration_service_row,
            encode_integration_service_row,
        );
        assert!(mdo.contains(
            "<integrationServiceChannels uuid=\"66666666-6666-4666-8666-666666666604\">"
        ));
        assert!(mdo.contains("<messageDirection>Receive</messageDirection>"));

        let names = object_names("IntegrationService", &row).unwrap();
        assert_eq!(names.full_name, "IntegrationService.BusGateway");
        assert_eq!(names.types.len(), 2);
        assert_eq!(names.types[0].name, "IntegrationServiceManager.BusGateway");
        assert_eq!(
            names.types[1].name,
            "IntegrationServiceChannelManager.BusGateway.InboundEvents"
        );
        assert_eq!(
            names.children,
            vec![(
                "IntegrationService.BusGateway.IntegrationServiceChannel.InboundEvents".to_owned(),
                ch_id.to_owned()
            )]
        );
    }
}

#[test]
fn bot_round_trips_predefined_and_pictures() {
    let bot_id = "77777777-7777-4777-8777-777777777701";
    let pic_id = "77777777-7777-4777-8777-777777777702";
    let mut resolver = MapResolver::default();
    resolver.insert("CommonPicture.BotAvatar", pic_id);

    let mut obj = IrObject::new(ObjectKind::Bot, bot_id);
    obj.set(F_NAME, IrValue::Str("NotifyBot".to_owned()))
        .set(
            F_SYNONYM,
            IrValue::Localized(vec![("en".to_owned(), "Notify bot".to_owned())]),
        )
        .set(F_COMMENT, IrValue::Str(String::new()))
        .set(bot::F_PREDEFINED, IrValue::Bool(true))
        .set(
            bot::F_PICTURE,
            IrValue::Picture(PictureIr::Ref {
                reference: "CommonPicture.BotAvatar".to_owned(),
                load_transparent: false,
                pixel: None,
            }),
        );

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
        let (_, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::Bot,
            profile,
            &xml,
            &resolver,
            decode_bot_row,
            encode_bot_row,
        );
        assert!(mdo.contains("<predefined>true</predefined>"));
        assert!(mdo.contains("CommonPicture.BotAvatar"));
        let (_, bot) = ibcmd_metadata_model::metadata_model::export::ServiceDescriptor::prepare(
            bot::KIND,
            &row,
            profile.xml_version(),
        )
        .unwrap();
        let mut index = NameIndex::default();
        let errors = bot.diagnostics(&index, 3);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].target, pic_id);
        index.add_named_child("CommonPicture.BotAvatar", pic_id);
        assert!(bot.diagnostics(&index, 3).is_empty());
        let names = object_names("Bot", &row).unwrap();
        assert_eq!(names.full_name, "Bot.NotifyBot");
    }
}

#[test]
fn websocket_client_round_trips_all_profiles_and_validates_strictly() {
    let wsc_id = "88888888-8888-4888-8888-888888888801";
    let resolver = MapResolver::default();

    let mut obj = IrObject::new(ObjectKind::WebSocketClient, wsc_id);
    obj.set(F_NAME, IrValue::Str("LiveSocket".to_owned()))
        .set(F_SYNONYM, IrValue::Localized(Vec::new()))
        .set(F_COMMENT, IrValue::Str("Synthetic socket".to_owned()))
        .set(websocket_client::F_PREDEFINED, IrValue::Bool(true))
        .set(websocket_client::F_AUTO_CONNECT, IrValue::Bool(true))
        .set(
            websocket_client::F_SERVER_URL,
            IrValue::Str("wss://example.invalid/ws".to_owned()),
        )
        .set(
            websocket_client::F_USER,
            IrValue::Str("svc_user".to_owned()),
        )
        .set(
            websocket_client::F_PASSWORD,
            IrValue::Str("svc_pass".to_owned()),
        )
        .set(
            websocket_client::F_HEADERS,
            IrValue::KeyValueStrings(vec![
                ("X-Client".to_owned(), "synthetic".to_owned()),
                ("X-Empty".to_owned(), String::new()),
            ]),
        )
        .set(websocket_client::F_USE_OS_PROXY, IrValue::Bool(true))
        .set(
            websocket_client::F_USE_OS_AUTHENTICATION,
            IrValue::Bool(false),
        )
        .set(websocket_client::F_TIMEOUT, IrValue::UInt(45));

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1, ProfileId::V8_5_4] {
        let xml = encode_metadata_xml_with_resolver(&obj, profile, &resolver).unwrap();
        let (_, row, mdo) = round_trip_xml_brace_edt(
            ObjectKind::WebSocketClient,
            profile,
            &xml,
            &resolver,
            decode_websocket_client_row,
            encode_websocket_client_row,
        );
        assert!(mdo.contains("<serverURL>wss://example.invalid/ws</serverURL>"));
        assert!(mdo.contains("<timeout>45</timeout>"));

        // Verify compile_descriptor -> export_descriptor round-trip including 2.22 rev-4 headers!
        let ctx = DescriptorContext::standalone(profile.xml_version());
        let compiled = compile_descriptor(
            "WebSocketClient",
            Path::new("WebSocketClients/LiveSocket.xml"),
            xml.as_bytes(),
            &ctx,
        )
        .unwrap();
        let export_ctx = ExportContext {
            names: NameIndex::default(),
            version: profile.xml_version().to_owned(),
            compat: Compat(8, 3, 27),
        };
        let exported = export_descriptor("WebSocketClient", &compiled, &export_ctx).unwrap();
        assert_eq!(exported, xml);

        let compiled_tree = parse_row(&compiled).unwrap();
        let names = object_names("WebSocketClient", &compiled_tree).unwrap();
        assert_eq!(names.full_name, "WebSocketClient.LiveSocket");
        assert_eq!(names.uuid, wsc_id);

        if profile == ProfileId::V8_5_4 {
            // Confirm 2.22 actually wrote the 11-member rev-4 header and exported back cleanly.
            let text = String::from_utf8(compiled).unwrap();
            assert!(text.contains(",0,3}"), "{text}");
        } else {
            assert_eq!(serialize_row(&row), compiled);
        }
    }

    // Strict rejection: duplicate property and non-KeyAndValue header entry must fail closed.
    let valid_xml = encode_metadata_xml_with_resolver(&obj, ProfileId::V8_5_1, &resolver).unwrap();
    let bad_dup = valid_xml.replace(
        "<Timeout>45</Timeout>",
        "<Timeout>45</Timeout><Timeout>45</Timeout>",
    );
    let ctx = DescriptorContext::standalone("2.21");
    assert!(
        compile_descriptor(
            "WebSocketClient",
            Path::new("WebSocketClients/LiveSocket.xml"),
            bad_dup.as_bytes(),
            &ctx,
        )
        .is_err()
    );
    let bad_header = valid_xml.replace("v8:KeyAndValue", "xs:string");
    assert!(
        compile_descriptor(
            "WebSocketClient",
            Path::new("WebSocketClients/LiveSocket.xml"),
            bad_header.as_bytes(),
            &ctx,
        )
        .is_err()
    );
}

#[test]
fn stored_subsystem_projects_late_children_and_renamed_content() {
    use ibcmd_ir::brace_codec::subsystem_child_names;
    use ibcmd_ir::typed_value::metadata_ref_uuid;

    let branch = "Subsystem.OpsRoot.Subsystem.OpsBranch";
    let branch_id = "11111111-1111-4111-8111-111111111102";
    let leaf_id = "11111111-1111-4111-8111-111111111103";
    let cat_id = "ffffffff-1111-4111-8111-111111111104";
    let doc_id = "11111111-1111-4111-8111-111111111105";
    let mut source = IrObject::new(ObjectKind::Subsystem, branch_id);
    source.set(F_NAME, IrValue::Str("OpsBranch".into()));
    source.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".into(), "Branch".into())]),
    );
    source.set(F_COMMENT, IrValue::Str(String::new()));
    source.set(subsystem::F_INCLUDE_HELP_IN_CONTENTS, IrValue::Bool(true));
    source.set(
        subsystem::F_INCLUDE_IN_COMMAND_INTERFACE,
        IrValue::Bool(true),
    );
    source.set(subsystem::F_USE_ONE_COMMAND, IrValue::Bool(true));
    source.set(
        subsystem::F_EXPLANATION,
        IrValue::Localized(vec![("en".into(), "Help".into())]),
    );
    source.set(subsystem::F_PICTURE, IrValue::Picture(PictureIr::default()));
    source.set(
        subsystem::F_CONTENT,
        IrValue::RefList(vec!["Catalog.Alpha".into(), "Document.Beta".into()]),
    );
    source.child_names.push("OpsLeaf".into());

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let mut names = MapResolver::default();
        names.insert(branch, branch_id);
        names.insert("Catalog.Alpha", cat_id);
        names.insert("Document.Beta", doc_id);
        names.insert(format!("{branch}.Subsystem.OpsLeaf"), leaf_id);
        let row = encode_subsystem_row(&source, profile, &names).unwrap();
        let pending =
            decode_subsystem_row(&row, profile, &ibcmd_ir::list_storage::StoredIds).unwrap();
        assert_eq!(
            encode_subsystem_row(&pending, profile, &MapResolver::default()).unwrap(),
            row
        );
        let si = project_subsystem_si(&pending, profile, &MapResolver::default()).unwrap();
        assert_eq!(si.content_uuids_reversed, [doc_id, cat_id]);
        let content = Brace::List(vec![
            Brace::num(0),
            Brace::num(2),
            metadata_ref_uuid(cat_id),
            metadata_ref_uuid(doc_id),
        ]);
        for wire in ["{0,0}", "{0}"] {
            let mut empty = row.clone();
            let fields = empty.as_list_mut().unwrap()[1].as_list_mut().unwrap();
            let slot = fields.iter_mut().find(|field| **field == content).unwrap();
            *slot = parse_row(wire.as_bytes()).unwrap();
            let direct = decode_subsystem_row(&empty, profile, &names).unwrap();
            assert_eq!(
                direct.get(subsystem::F_CONTENT),
                Some(&IrValue::RefList(vec![]))
            );
            let stored = decode_subsystem_row(&empty, profile, &ibcmd_ir::list_storage::StoredIds)
                .unwrap_or_else(|error| panic!("{profile:?} {wire}: {error:#}"));
            assert_eq!(
                encode_subsystem_row(&stored, profile, &MapResolver::default()).unwrap(),
                empty
            );
            assert_eq!(
                encode_metadata_xml_with_resolver(&stored, profile, &names).unwrap(),
                encode_metadata_xml_with_resolver(&direct, profile, &names).unwrap()
            );
        }
        for (cat, doc, leaf) in [
            ("Catalog.Alpha", "Document.Beta", "OpsLeaf"),
            ("Catalog.Parts", "Document.Sale", "Details"),
        ] {
            let mut index = MapResolver::default();
            index.insert(branch, branch_id);
            index.insert(cat, cat_id);
            index.insert(doc, doc_id);
            assert!(encode_metadata_xml_with_resolver(&pending, profile, &index).is_err());
            assert_eq!(pending.child_uuids, [leaf_id]);
            assert!(subsystem_child_names(&pending, &index).is_err());
            index.insert(format!("Subsystem.Other.Subsystem.{leaf}"), leaf_id);
            assert!(subsystem_child_names(&pending, &index).is_err());
            index.insert(format!("{branch}.Subsystem.{leaf}"), leaf_id);
            assert_eq!(subsystem_child_names(&pending, &index).unwrap(), [leaf]);

            let xml = encode_metadata_xml_with_resolver(&pending, profile, &index).unwrap();
            let mut unrelated = MapResolver::default();
            unrelated.insert(branch, branch_id);
            unrelated.insert(cat, cat_id);
            unrelated.insert(doc, doc_id);
            unrelated.insert(format!("Subsystem.{leaf}"), leaf_id);
            let from_xml = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                ObjectKind::Subsystem,
                profile,
                true,
                &unrelated,
            )
            .unwrap();
            assert_eq!(from_xml.child_names, [leaf]);
            assert!(from_xml.child_uuids.is_empty());
            let error = encode_subsystem_row(&from_xml, profile, &unrelated).unwrap_err();
            assert!(error.to_string().contains("unresolved child subsystem"));
            let item =
                |name: &str| format!(r#"<xr:Item xsi:type="xr:MDObjectRef">{name}</xr:Item>"#);
            assert!(xml.find(&item(cat)).unwrap() < xml.find(&item(doc)).unwrap());
            let (decoded, rebuilt, mdo) = round_trip_xml_brace_edt(
                ObjectKind::Subsystem,
                profile,
                &xml,
                &index,
                decode_subsystem_row,
                encode_subsystem_row,
            );
            assert_eq!(
                encode_edt_mdo_with_resolver(&pending, profile, &index).unwrap(),
                mdo
            );
            assert_eq!(decoded.child_names, [leaf]);
            assert_eq!(decoded.child_uuids, [leaf_id]);
            assert_eq!(rebuilt, row);
            assert!(mdo.contains(&format!("<subsystems>{leaf}</subsystems>")));
            assert!(
                mdo.find(&format!("<content>{cat}</content>")).unwrap()
                    < mdo.find(&format!("<content>{doc}</content>")).unwrap()
            );
            let si = project_subsystem_si(&decoded, profile, &index).unwrap();
            assert_eq!(si.content_uuids_reversed, [doc_id, cat_id]);
        }
    }
}

#[test]
fn subsystem_content_keeps_uuid_of_a_deleted_object() -> anyhow::Result<()> {
    let sub_id = "11111111-1111-4111-8111-111111111101";
    let known_id = "11111111-1111-4111-8111-111111111102";
    let gone_id = "30000000-0000-4000-8000-000000000009";
    let dtr = ibcmd_format_schema::DESIGN_TIME_REFERENCE_CLASS_ID;
    let sub_col = ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID;
    let header = format!(r#"{{0,{{0,0,{sub_id}}},"Root",{{0}},""}}"#);
    let picture = r#"{4,0,{0},"",-1,-1,1,0,""}"#;
    let content =
        format!("{{0,2,{{\"#\",{dtr},{{1,{known_id}}}}},{{\"#\",{dtr},{{1,{gone_id}}}}}}}");
    let text =
        format!("{{1,{{22,{header},1,{{0,0}},0,{picture},{{0}},{content},1}},1,{{{sub_col},0}}}}");
    let row = parse_row(text.as_bytes())?;

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let (_, prepared) = DeferredDescriptor::prepare("Subsystem", &row, profile.xml_version())
            .expect("subsystem descriptor");
        let mut names = NameIndex::default();
        names.insert_name(known_id, "CommonModule.Known");
        let direct = |names| {
            export_descriptor(
                "Subsystem",
                text.as_bytes(),
                &ExportContext {
                    names,
                    version: profile.xml_version().into(),
                    compat: Compat(8, 3, 27),
                },
            )
        };
        // Standalone direct inspection historically preserves raw content.
        assert!(direct(names.clone())?.contains(gone_id));
        assert!(prepared.render(&names).is_err());
        names.set_absent_targets(Default::default(), NamePass::Complete(Default::default()));
        let xml = prepared.render(&names)?;
        assert_eq!(direct(names.clone())?, xml);
        assert!(
            xml.contains(r#"<xr:Item xsi:type="xr:MDObjectRef">CommonModule.Known</xr:Item>"#),
            "{xml}"
        );
        assert!(
            xml.contains(&format!(
                r#"<xr:Item xsi:type="xr:MDObjectRef">{gone_id}</xr:Item>"#
            )),
            "{xml}"
        );

        // A stored row that failed the name pass hides an object the export
        // cannot rule out: the refusal stays.
        let mut failed = names;
        failed.set_absent_targets(
            [gone_id.to_owned()].into(),
            NamePass::Complete(Default::default()),
        );
        let error = prepared.render(&failed).unwrap_err();
        assert!(error.to_string().contains(gone_id), "{error}");

        assert!(direct(failed).unwrap_err().to_string().contains(gone_id));

        // The same XML compiles back to the stored pair of identities.
        let mut resolver = MapResolver::default();
        resolver.insert("CommonModule.Known", known_id);
        let decoded = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::Subsystem,
            profile,
            true,
            &resolver,
        )?;
        let back = encode_subsystem_row(&decoded, profile, &resolver)?;
        // Both identities are stored again, the known one and the absent one,
        // in the same list the source row holds.
        let fields = back.as_list().unwrap()[1].as_list().unwrap();
        let expected = parse_row(content.as_bytes())?;
        assert!(fields.contains(&expected), "{back:?}");
        let mut context = DescriptorContext::standalone(profile.xml_version());
        context
            .index
            .children
            .insert("CommonModule.Known".into(), known_id.into());
        let compiled = compile_descriptor(
            "Subsystem",
            Path::new("Subsystems/Root.xml"),
            xml.as_bytes(),
            &context,
        )?;
        let compiled = parse_row(&compiled)?;
        let fields = compiled.as_list().unwrap()[1].as_list().unwrap();
        assert!(fields.contains(&expected), "{compiled:?}");
    }
    Ok(())
}

#[test]
fn constant_choice_parameter_keeps_absent_type_pair() -> anyhow::Result<()> {
    use ibcmd_format_schema::basic_feature;

    let const_id = "44444444-4444-4444-8444-444444444401";
    let unknown_type = "cab00000-0000-4000-8000-000000000001";
    let nil = "00000000-0000-0000-0000-000000000000";
    let value = "44444444-4444-4444-8444-444444444408";

    let mut object = IrObject::new(ObjectKind::Constant, const_id);
    object.generated_types = [
        (
            "Manager",
            "44444444-4444-4444-8444-444444444402",
            "44444444-4444-4444-8444-444444444403",
        ),
        (
            "ValueManager",
            "44444444-4444-4444-8444-444444444404",
            "44444444-4444-4444-8444-444444444405",
        ),
        (
            "ValueKey",
            "44444444-4444-4444-8444-444444444406",
            "44444444-4444-4444-8444-444444444407",
        ),
    ]
    .map(|(category, type_id, value_id)| GeneratedTypeIr {
        category: category.into(),
        type_id: type_id.into(),
        value_id: value_id.into(),
    })
    .into();
    object.set(F_NAME, IrValue::Str("TenantFlag".into()));
    object.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse_row(br#"{"Pattern",{"N",10,0,0}}"#)?),
    );
    let empty = MapResolver::default();
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        for target in [nil, value] {
            let pair = format!("{unknown_type}.{target}");
            object.set(
                basic_feature::F_CHOICE_PARAMETERS,
                IrValue::ChoiceParameters(vec![ChoiceParameterIr {
                    name: "Filter.State".into(),
                    value: TypedValueIr::DesignTimeRef(pair.clone()),
                }]),
            );
            let row = encode_constant_row(&object, profile, &empty)?;
            let (_, prepared) =
                DeferredDescriptor::prepare("Constant", &row, profile.xml_version())
                    .expect("constant descriptor");
            // An empty inventory whose name pass named every row it covers: the
            // type id is provably absent, so the pair is written.
            let mut absent = NameIndex::default();
            absent.set_absent_targets(Default::default(), NamePass::Complete(Default::default()));
            let xml = prepared.render(&absent)?;
            assert!(
                xml.contains(&format!(
                    r#"<app:value xsi:type="xr:DesignTimeRef">{pair}</app:value>"#
                )),
                "{xml}"
            );

            // A type known only by an override is not absent.
            absent.insert_type_override(unknown_type, "cfg:AnyRef");
            assert!(prepared.render(&absent).is_err());

            // A failed name pass hides the generated types: the refusal stays.
            let mut failed = NameIndex::default();
            failed.set_absent_targets(
                Default::default(),
                NamePass::Incomplete {
                    first_kind: "Catalog",
                    first_uuid: "55555555-5555-4555-8555-555555555555".into(),
                    count: 1,
                },
            );
            let error = prepared.render(&failed).unwrap_err();
            assert!(
                error.to_string().contains("unknown design-time type"),
                "{error}"
            );

            // The pair in XML compiles back to the same stored value.
            let decoded = decode_metadata_xml_with_resolver(
                xml.as_bytes(),
                ObjectKind::Constant,
                profile,
                true,
                &empty,
            )?;
            assert_eq!(encode_constant_row(&decoded, profile, &empty)?, row);
            let compiled = compile_descriptor(
                "Constant",
                Path::new("Constants/TenantFlag.xml"),
                xml.as_bytes(),
                &DescriptorContext::standalone(profile.xml_version()),
            )?;
            assert_eq!(parse_row(&compiled)?, row);
        }
    }
    Ok(())
}
