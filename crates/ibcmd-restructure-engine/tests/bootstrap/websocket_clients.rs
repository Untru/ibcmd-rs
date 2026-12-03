use super::*;
use ibcmd_metadata_model::metadata_model::{
    common::Header, export::write_document, websocket_client::WebSocketClient,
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
    let version = match profile {
        BootstrapProfile::Platform83 => "2.20",
        BootstrapProfile::Platform85 => "2.21",
    };
    for (uuid, name) in [
        (DEFAULT, "WscSeedDefault"),
        (RICH, "WscSeedRich"),
        (AUTO, "WscSeedAuto"),
        (SKIP, "WscSeedSkip"),
    ] {
        let rich = uuid == RICH;
        let auto = uuid == AUTO;
        let model = WebSocketClient {
            header: Header {
                uuid: uuid.into(),
                name: name.into(),
                ..Default::default()
            },
            predefined: uuid != SKIP,
            auto_connect: auto || uuid == SKIP,
            server_url: if rich {
                "ws://127.0.0.1:9/lab".into()
            } else if auto {
                "ws://127.0.0.1:9/autoconn".into()
            } else {
                String::new()
            },
            user: if rich {
                "Synthetic User".into()
            } else {
                String::new()
            },
            password: if rich {
                "Synthetic Password".into()
            } else {
                String::new()
            },
            headers: if rich {
                vec![
                    ("X-Lab".into(), "alpha & beta".into()),
                    ("X-More".into(), "quote \" test".into()),
                ]
            } else {
                Vec::new()
            },
            use_os_proxy: rich || uuid == SKIP,
            use_os_authentication: rich || auto,
            timeout: if rich {
                45
            } else if auto {
                5
            } else {
                30
            },
        };
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<WebSocketClient>{name}</WebSocketClient></ChildObjects>"),
            )
            .into_bytes();
        files.push((
            source.join(format!("WebSocketClients/{name}.xml")),
            Arc::new(write_document(&model.to_xml().unwrap(), version).into_bytes()),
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

#[test]
fn predefined_websocket_clients_seed_existing_core_relation() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                websocket_clients: true,
                ..Default::default()
            },
        );
        let seed = plan(&input, &opts).unwrap();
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
    }
}
