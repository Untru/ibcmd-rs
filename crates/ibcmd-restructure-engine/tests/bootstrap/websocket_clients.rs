use super::*;
use ibcmd_format_schema::{ObjectKind, ProfileId, md_object as md, websocket_client as wsc};
use ibcmd_ir::{
    ir::{IrObject, IrValue},
    xml_codec::encode_metadata_xml,
};
use ibcmd_restructure::initial::{InitialValue, reference_storage_bytes};

const DEFAULT: &str = "1e101010-5010-4010-8010-111111111111";
const RICH: &str = "2e202020-5020-4020-8020-222222222222";
const AUTO: &str = "3e303030-5030-4030-8030-333333333333";
const SKIP: &str = "4e404040-5040-4040-8040-444444444444";

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let schema_profile = match profile {
        BootstrapProfile::Platform83 => ProfileId::V8_3_27,
        BootstrapProfile::Platform85 => ProfileId::V8_5_1,
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
    };
    for (uuid, name) in [
        (DEFAULT, "WscSeedDefault"),
        (RICH, "WscSeedRich"),
        (AUTO, "WscSeedAuto"),
        (SKIP, "WscSeedSkip"),
    ] {
        let rich = uuid == RICH;
        let auto = uuid == AUTO;
        let mut model = IrObject::new(ObjectKind::WebSocketClient, uuid);
        model
            .set(md::F_NAME, IrValue::Str(name.into()))
            .set(md::F_SYNONYM, IrValue::Localized(Vec::new()))
            .set(md::F_COMMENT, IrValue::Str(String::new()))
            .set(wsc::F_PREDEFINED, IrValue::Bool(uuid != SKIP))
            .set(wsc::F_AUTO_CONNECT, IrValue::Bool(auto || uuid == SKIP))
            .set(
                wsc::F_SERVER_URL,
                IrValue::Str(if rich {
                    "ws://127.0.0.1:9/lab".into()
                } else if auto {
                    "ws://127.0.0.1:9/autoconn".into()
                } else {
                    String::new()
                }),
            )
            .set(
                wsc::F_USER,
                IrValue::Str(if rich {
                    "Synthetic User".into()
                } else {
                    String::new()
                }),
            )
            .set(
                wsc::F_PASSWORD,
                IrValue::Str(if rich {
                    "Synthetic Password".into()
                } else {
                    String::new()
                }),
            )
            .set(
                wsc::F_HEADERS,
                IrValue::KeyValueStrings(if rich {
                    vec![
                        ("X-Lab".into(), "alpha & beta".into()),
                        ("X-More".into(), "quote \" test".into()),
                    ]
                } else {
                    Vec::new()
                }),
            )
            .set(wsc::F_USE_OS_PROXY, IrValue::Bool(rich || uuid == SKIP))
            .set(wsc::F_USE_OS_AUTHENTICATION, IrValue::Bool(rich || auto))
            .set(
                wsc::F_TIMEOUT,
                IrValue::UInt(if rich {
                    45
                } else if auto {
                    5
                } else {
                    30
                }),
            );
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<WebSocketClient>{name}</WebSocketClient></ChildObjects>"),
            )
            .into_bytes();
        files.push((
            source.join(format!("WebSocketClients/{name}.xml")),
            Arc::new(
                encode_metadata_xml(&model, schema_profile)
                    .unwrap()
                    .into_bytes(),
            ),
        ));
    }
}

fn expected_payload(text: &str) -> InitialValue {
    let plain = format!("\u{feff}{text}");
    let mut result = vec![1, 1];
    result.extend((plain.len() as u64).to_le_bytes());
    result.extend(plain.into_bytes());
    InitialValue::Blob(result)
}

pub(super) fn core_schema() -> Vec<u8> {
    // Minimal generated core schema projection; unlike application
    // fixtures it is present in every measured empty native infobase.
    concat!(
        r#"{0,{1,{"WebSocketClients","N",3,"",{8,"#,
        r#"{"ID",0,{1,{"B",16,0,"",0}},"",0},"#,
        r#"{"WSCKey",0,{1,{"S",2147483748,0,"",0}},"",0},"#,
        r#"{"MetadataID",0,{1,{"B",16,0,"",0}},"",0},"#,
        r#"{"ServerURL",0,{1,{"S",2147483903,0,"",0}},"",0},"#,
        r#"{"Predefined",0,{1,{"L",0,0,"",0}},"",0},"#,
        r#"{"ConnectionParameters",0,{1,{"B",2147483648,0,"",0}},"",0},"#,
        r#"{"IBUserName",1,{1,{"S",2147483748,0,"",0}},"",0},"#,
        r#"{"AutoConnect",0,{1,{"L",0,0,"",0}},"",0}"#,
        r#"},{0},{0},1,"S",{0},{0},"",0,0}}}"#,
    )
    .as_bytes()
    .to_vec()
}

#[test]
fn predefined_websocket_clients_seed_existing_core_relation() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = source_with_additions(
            profile,
            false,
            None,
            false,
            None,
            SourceAdditions {
                websocket_clients: true,
                ..Default::default()
            },
        )
        .0;
        input.schema = core_schema();
        let seed = plan(&input, &opts).unwrap();
        assert_eq!(
            seed.names
                .number_of(ibcmd_restructure::brace::NIL_UUID, "Consts"),
            Some(53)
        );
        assert!(
            !seed
                .created_tables
                .iter()
                .any(|table| table.name.eq_ignore_ascii_case("_WebSocketClients"))
        );
        let [group] = seed.existing_initial_rows.as_slice() else {
            panic!("missing existing native WebSocketClients seed")
        };
        assert_eq!(group.table(), "_WebSocketClients");
        assert_eq!(group.rows().len(), 3);
        use ibcmd_restructure::initial::{
            validate_existing_initial_tables, validate_initial_tables,
        };
        validate_existing_initial_tables(&input.schema, &seed.existing_initial_rows).unwrap();
        assert!(
            validate_existing_initial_tables(&input.schema, &[group.clone(), group.clone()])
                .is_err()
        );
        assert!(
            validate_initial_tables(
                std::slice::from_ref(group.definition()),
                &seed.existing_initial_rows
            )
            .is_err()
        );
        let defaults = expected_payload(concat!(
            "{\"#\",8705f691-03df-49e1-a063-2ac0010cfe7e,\r\n",
            "{1,30,\"\",\"\",0,0,0,\r\n{3,0,0,1,0},\r\n",
            "{0},00000000-0000-0000-0000-000000000000,0}\r\n}"
        ));
        let rich = expected_payload(concat!(
            "{\"#\",8705f691-03df-49e1-a063-2ac0010cfe7e,\r\n",
            "{1,45,\"Synthetic User\",\"Synthetic Password\",1,1,0,\r\n{3,0,0,1,0},\r\n",
            "{2,\r\n{\r\n{\"S\",\"X-More\"},\r\n{\"S\",\"quote \"\" test\"}\r\n},\r\n{\r\n{\"S\",\"X-Lab\"},\r\n{\"S\",\"alpha & beta\"}\r\n}\r\n},00000000-0000-0000-0000-000000000000,0}\r\n}"
        ));
        let auto = expected_payload(concat!(
            "{\"#\",8705f691-03df-49e1-a063-2ac0010cfe7e,\r\n",
            "{1,5,\"\",\"\",0,1,0,\r\n{3,0,0,1,0},\r\n",
            "{0},00000000-0000-0000-0000-000000000000,0}\r\n}"
        ));
        let mut identities = std::collections::BTreeSet::new();
        for (uuid, url, payload, auto) in [
            (DEFAULT, "", defaults, false),
            (RICH, "ws://127.0.0.1:9/lab", rich, false),
            (AUTO, "ws://127.0.0.1:9/autoconn", auto, true),
        ] {
            let row = group
                .rows()
                .iter()
                .find(|r| r[1] == InitialValue::Text(uuid.into()))
                .unwrap();
            let InitialValue::GeneratedBinary16(id) = row[0] else {
                panic!("missing generated WSC instance ID")
            };
            assert!(identities.insert(id));
            assert_ne!(id, [0; 16]);
            assert_eq!(id[8] >> 4, 4, "native instance UUID version");
            assert_eq!(id[0] >> 6, 2, "native instance UUID variant");
            let metadata = Uuid::parse_str(uuid).unwrap();
            assert_eq!(
                row[2],
                InitialValue::Binary16(reference_storage_bytes(metadata.as_bytes()))
            );
            assert_eq!(row[3], InitialValue::Text(url.into()));
            assert_eq!(row[4], InitialValue::Boolean(true));
            assert_eq!(row[5], payload);
            assert_eq!(row[6], InitialValue::EmptyString);
            assert_eq!(row[7], InitialValue::Boolean(auto));
        }
        assert_eq!(
            seed.existing_initial_rows,
            plan(&input, &opts).unwrap().existing_initial_rows
        );
        let next = BootstrapOptions {
            mobile_generation: Uuid::new_v4(),
            ..opts.clone()
        };
        assert_ne!(
            seed.existing_initial_rows,
            plan(&input, &next).unwrap().existing_initial_rows
        );
        let mut altered = input.clone();
        altered.schema = String::from_utf8(altered.schema)
            .unwrap()
            .replace(r#""IBUserName",1"#, r#""IBUserName",0"#)
            .into_bytes();
        assert!(
            plan(&altered, &opts).is_err(),
            "must refuse altered core schema before publication"
        );
    }
}
