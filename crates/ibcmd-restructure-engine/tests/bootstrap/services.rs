use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan;

pub(super) struct Service {
    kind: &'static str,
    properties: &'static str,
}

const STATIC: &[Service] = &[
    Service {
        kind: "HTTPService",
        properties: "<RootURL>api</RootURL><ReuseSessions>AutoUse</ReuseSessions><SessionMaxAge>20</SessionMaxAge>",
    },
    Service {
        kind: "WebService",
        properties: "<Namespace>urn:example:service</Namespace><XDTOPackages/><DescriptorFileName>service.1cws</DescriptorFileName><ReuseSessions>AutoUse</ReuseSessions><SessionMaxAge>20</SessionMaxAge>",
    },
    Service {
        kind: "SessionParameter",
        properties: "<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>",
    },
    Service {
        kind: "XDTOPackage",
        properties: "<Namespace>urn:example:package</Namespace>",
    },
];

const MANAGERS: &[Service] = &[
    Service {
        kind: "WSReference",
        properties: "<LocationURL/>",
    },
    Service {
        kind: "SettingsStorage",
        properties: "<DefaultSaveForm/><DefaultLoadForm/><AuxiliarySaveForm/><AuxiliaryLoadForm/>",
    },
];

pub(super) fn append(
    services: &[Service],
    source: &std::path::Path,
    version: &str,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let mut children = String::new();
    for (ordinal, service) in services.iter().enumerate() {
        let kind = service.kind;
        let folder = ibcmd_metadata_model::metadata_model::index::ROOT_COLLECTIONS
            .iter()
            .find_map(|(folder, name)| (*name == kind).then_some(*folder))
            .unwrap();
        let name = format!("Example{ordinal}");
        let owner = Uuid::from_u128(0x83cc30fe_acfb_4d56_b7ee_73b4c5452600 + ordinal as u128);
        let properties = service.properties;
        let internal = if matches!(
            kind,
            "WSReference" | "SettingsStorage" | "IntegrationService"
        ) {
            let type_id = Uuid::from_u128(owner.as_u128() + 0x1000);
            let value_id = Uuid::from_u128(owner.as_u128() + 0x2000);
            format!(
                r#"<InternalInfo xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"><xr:GeneratedType name="{kind}Manager.{name}" category="Manager"><xr:TypeId>{type_id}</xr:TypeId><xr:ValueId>{value_id}</xr:ValueId></xr:GeneratedType></InternalInfo>"#
            )
        } else {
            String::new()
        };
        let xml = format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="{version}">
            <{kind} uuid="{owner}">{internal}
                <Properties><Name>{name}</Name><Synonym/><Comment/>{properties}</Properties>
                <ChildObjects/>
            </{kind}>
        </MetaDataObject>"#
        );
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
        files.push((
            source.join(folder).join(format!("{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    *configuration = String::from_utf8(std::mem::take(configuration))
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

fn source(profile: BootstrapProfile, services: &'static [Service]) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        None,
        false,
        None,
        SourceAdditions {
            services,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn ordinary_websocket_clients_reserve_consts_without_existing_rows() {
    const ORDINARY: &[Service] = &[Service {
        kind: "WebSocketClient",
        properties: "<Predefined>false</Predefined><AutoConnect>false</AutoConnect><ServerURL/><User/><Password/><Headers/><UseOSProxy>false</UseOSProxy><UseOSAuthentication>false</UseOSAuthentication><Timeout>30</Timeout>",
    }];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = source(profile, ORDINARY);
        let seed = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        assert_eq!(
            seed.names
                .number_of(ibcmd_restructure::brace::NIL_UUID, "Consts"),
            Some(53)
        );
        assert!(seed.existing_initial_rows.is_empty());
    }
}

fn cache(plan: &BootstrapPlan, key: &str) -> Vec<u8> {
    inflate(&plan.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
}

#[test]
fn initial_bot_queues_and_integration_relations_match_both_profiles() {
    use ibcmd_restructure_engine::restructure::caches::type_index::TypeIndex;
    const INTEGRATION: Service = Service {
        kind: "IntegrationService",
        properties: "<ExternalIntegrationServiceAddress/>",
    };
    const COHORT: &[Service] = &[
        Service {
            kind: "Bot",
            properties: "<Predefined>true</Predefined><Picture/>",
        },
        Service {
            kind: "Bot",
            properties: "<Predefined>false</Predefined><Picture/>",
        },
        INTEGRATION,
        INTEGRATION,
        INTEGRATION,
    ];
    // Normalized records from the dual-profile controls in #821.
    let layouts = [
        (
            "IntegServiceSettings",
            r#"{"@NAME@","N",@NUMBER@,"",{2,{"Active",0,{1,{"L",0,0,"",0}},"",0},{"Content",1,{1,{"B",2147483648,0,"",0}},"",0}},{0},{0},1,"S",{0},{0},"",0,0}"#,
        ),
        (
            "IntegServiceMsgBody",
            r#"{"@NAME@","N",@NUMBER@,"",{4,{"MessageBodyId",0,{1,{"B",16,0,"",0}},"",0},{"MessageBodyPartPosition",0,{1,{"N",10,0,"",0}},"",0},{"MessageBodyPart",0,{1,{"B",2147483648,0,"",0}},"",0},{"ExpirationDate",0,{1,{"T",0,0,"",0}},"",0}},{0},{2,{"MessageBodyIdMessageBodyPartPosition",1,{2,"MessageBodyId","MessageBodyPartPosition"},1,0,0,{0},0,0},{"ExpirationDate",0,{1,"ExpirationDate"},0,0,0,{0},0,0}},1,"S",{0},{0},"",0,0}"#,
        ),
        (
            "IntegServiceExtMsgBody",
            r#"{"@NAME@","N",@NUMBER@,"",{2,{"MessageBodyKey",0,{1,{"S",2147484160,0,"",0}},"",0},{"ExpirationDate",0,{1,{"T",0,0,"",0}},"",0}},{0},{2,{"MessageBodyKey",1,{1,"MessageBodyKey"},1,0,0,{0},0,0},{"ExpirationDate",0,{1,"ExpirationDate"},0,0,0,{0},0,0}},1,"S",{0},{0},"",0,0}"#,
        ),
    ];

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for services in [&COHORT[..2], &COHORT[2..3], COHORT] {
            let input = source(profile, services);
            let plan = plan(&input, &opts).unwrap();
            let managers = TypeIndex::parse(&cache(&plan, rows::TYPE_INDEX)).unwrap();
            let mut table_names = Vec::new();
            let owners = |kind| {
                if services.iter().any(|s| s.kind == kind) {
                    descriptor_names(&input, kind)
                } else {
                    Vec::new()
                }
            };
            for owner in owners("IntegrationService") {
                let entry = managers
                    .sections
                    .iter()
                    .flat_map(|s| &s.entries)
                    .find(|e| e.object == owner)
                    .unwrap();
                assert_eq!(entry.types.len(), 1);
                assert_eq!(entry.types[0].index, 0);
                for (kind, layout) in layouts {
                    let number = plan.names.number_of(&owner, kind).unwrap();
                    let name = format!("{kind}{number}");
                    let expected = layout
                        .replace("@NAME@", &name)
                        .replace("@NUMBER@", &number.to_string());
                    assert_eq!(
                        plan.schema.tables()[plan.schema.position(&name).unwrap()],
                        ibcmd_restructure::brace::parse_row_strict(expected.as_bytes()).unwrap()
                    );
                    table_names.push((number, name));
                }
            }
            for owner in owners("Bot") {
                let number = plan.names.number_of(&owner, "EcsBotInQueue").unwrap();
                let name = format!("EcsBotInQueue{number}");
                let queue = plan
                    .created_tables
                    .iter()
                    .find(|t| t.name == format!("_{name}"))
                    .unwrap();
                assert_eq!(
                    queue
                        .columns
                        .iter()
                        .map(|c| c.name.to_ascii_lowercase())
                        .collect::<Vec<_>>(),
                    [
                        "_messageid",
                        "_position",
                        "_recipientcode",
                        "_expirationdate",
                        "_processed",
                        "_messageheader",
                        "_messagebody"
                    ]
                );
                assert_eq!(queue.indexes.len(), 2);
                assert!(queue.indexes.iter().all(|i| i.unique));
                table_names.push((number, name));
            }
            assert_eq!(plan.created_tables.len(), table_names.len());
            assert!(plan.initial_rows.is_empty());
            assert!(
                table_names
                    .windows(2)
                    .all(|pair| pair[0].0 + 1 == pair[1].0)
            );
            for (actual, (_, name)) in plan.created_tables.iter().zip(table_names) {
                assert_eq!(actual.name, format!("_{name}"));
            }
        }
        let unresolved = source(
            profile,
            &[Service {
                kind: "IntegrationService",
                properties: "<ExternalIntegrationServiceAddress>urn:external</ExternalIntegrationServiceAddress>",
            }],
        );
        let failure = plan(&unresolved, &opts).expect_err("accepted unverified service address");
        assert!(
            format!("{failure:#}").contains("external address"),
            "{failure:#}"
        );
    }
}

#[test]
fn service_managers_publish_only_the_declared_type_slot() {
    use ibcmd_restructure_engine::restructure::caches::type_index::TypeIndex;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let before = plan(&profile_input(profile), &opts).unwrap();
        for cases in [&MANAGERS[..1], &MANAGERS[1..], MANAGERS] {
            let input = source(profile, cases);
            let result = plan(&input, &opts).unwrap();
            assert_eq!(result.schema.to_text(), before.schema.to_text());
            assert_eq!(result.created_tables, before.created_tables);
            assert_eq!(
                cache(&before, rows::TYPE_SETS),
                cache(&result, rows::TYPE_SETS)
            );
            assert_eq!(
                cache(&before, rows::HELP_PROPS),
                cache(&result, rows::HELP_PROPS)
            );
            let reserve = cases.iter().any(|s| s.kind == "SettingsStorage");
            assert_eq!(result.names.max, before.names.max + u64::from(reserve));
            assert_eq!(
                result
                    .names
                    .number_of(ibcmd_restructure::brace::NIL_UUID, "Consts")
                    .is_some(),
                reserve
            );
            let index = TypeIndex::parse(&cache(&result, rows::TYPE_INDEX)).unwrap();
            for service in cases {
                let owner = descriptor_names(&input, service.kind).pop().unwrap();
                let entry = index
                    .sections
                    .iter()
                    .flat_map(|s| &s.entries)
                    .find(|e| e.object == owner)
                    .unwrap();
                let [slot] = entry.types.as_slice() else {
                    panic!("manager slot count")
                };
                let id = Uuid::parse_str(&owner).unwrap().as_u128();
                assert_eq!(slot.index, 0);
                assert_eq!(slot.type_id, Uuid::from_u128(id + 0x1000).to_string());
                assert_eq!(slot.value_id, Uuid::from_u128(id + 0x2000).to_string());
                let mut invalid = input.clone();
                let raw =
                    String::from_utf8(inflate(&invalid.staged_rows[&owner]).unwrap()).unwrap();
                invalid.staged_rows.insert(
                    owner.clone(),
                    deflate(raw.replace(&slot.value_id, &owner).as_bytes()).unwrap(),
                );
                regenerate_versions(&mut invalid);
                let error = plan(&invalid, &opts).expect_err("aliased manager value");
                assert!(format!("{error:#}").contains("identity"), "{error:#}");
            }
        }
    }
}

#[test]
fn client_application_layout_is_validated_and_retained() {
    use ibcmd_compiler_families::compiler::{
        bodies::interface_assets::{
            ClientApplicationInterfaceModel, ClientApplicationNode as Node,
            ClientApplicationPanelDef, client_application_interface_plaintext,
        },
        families::assets::{SourceAssetRegistry, SourceAssetRole},
    };
    let panel = Uuid::from_u128(42).to_string().parse().unwrap();
    let standard = ibcmd_format_schema::command_interface::CLIENT_APPLICATION_STANDARD_PANEL_DEFS
        [0]
    .parse()
    .unwrap();
    let model = ClientApplicationInterfaceModel {
        top: vec![Node::Group {
            id: Uuid::from_u128(43).to_string().parse().unwrap(),
            children: vec![Node::Panel {
                id: Uuid::from_u128(44).to_string().parse().unwrap(),
                uuid: panel,
                height: 1,
            }],
        }],
        bottom: vec![],
        left: vec![Node::Panel {
            id: Uuid::from_u128(45).to_string().parse().unwrap(),
            uuid: standard,
            height: 0,
        }],
        panel_defs: vec![
            ClientApplicationPanelDef {
                id: panel,
                standard: false,
                representation: None,
            },
            ClientApplicationPanelDef {
                id: standard,
                standard: true,
                representation: Some("4"),
            },
        ],
    };
    let plain = client_application_interface_plaintext(&model).unwrap();
    let mut unknown = model.clone();
    unknown.panel_defs[1].id = Uuid::from_u128(46).to_string().parse().unwrap();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = profile_input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let id = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
            &input.staged_rows["root"],
        )
        .unwrap();
        let root =
            ibcmd_restructure::brace::parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap())
                .unwrap();
        let group = root::export::configuration_service_facts(&root)
            .unwrap()
            .module_group_uuid;
        let suffix = SourceAssetRegistry
            .route("Configuration", SourceAssetRole::ClientApplicationInterface)
            .unwrap()
            .suffix();
        let name = format!("{group}{suffix}");
        let stored = deflate(&plain).unwrap();
        input.staged_rows.insert(name.clone(), stored.clone());
        regenerate_versions(&mut input);
        let result = plan(&input, &opts).unwrap();
        assert!(result.asset_rows.contains(&name));
        assert_eq!(input.staged_rows[&name], stored);
        for invalid in [
            plain[..plain.len() - 1].to_vec(),
            [plain.as_slice(), b"{0}"].concat(),
            client_application_interface_plaintext(&unknown).unwrap(),
        ] {
            let mut corrupt = input.clone();
            corrupt
                .staged_rows
                .insert(name.clone(), deflate(&invalid).unwrap());
            let error = plan(&corrupt, &opts).expect_err("accepted lossy client interface");
            assert!(
                format!("{error:#}").contains("client interface"),
                "{error:#}"
            );
        }
        input.staged_rows.remove(&name);
        input.staged_rows.insert(format!("{id}{suffix}"), stored);
        regenerate_versions(&mut input);
        assert!(plan(&input, &opts).is_err());
    }
}

#[test]
fn closed_services_change_only_the_registry() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = source(profile, STATIC);
        let before = plan(&profile_input(profile), &opts).unwrap();
        let after = plan(&input, &opts).unwrap();
        assert_eq!(before.names.to_text(), after.names.to_text());
        assert_eq!(before.schema.to_text(), after.schema.to_text());
        assert_eq!(before.initial_rows, after.initial_rows);
        assert_eq!(before.created_tables, after.created_tables);
        let other_caches = |plan: &BootstrapPlan| {
            plan.params
                .iter()
                .filter(|r| r.name.ends_with(".si") && r.name != rows::REGISTRY)
                .map(|r| (r.name.clone(), inflate(&r.bytes).unwrap()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(other_caches(&before), other_caches(&after));
        let registry = ibcmd_restructure_engine::si::parse(&cache(&after, rows::REGISTRY)).unwrap();
        for (ordinal, service) in STATIC.iter().enumerate() {
            let owner = descriptor_names(&input, service.kind).pop().unwrap();
            let record = registry.records.iter().find(|r| r.uuid == owner).unwrap();
            assert_eq!(record.name, format!("Example{ordinal}"));
            let mut extra = source(profile, STATIC);
            extra
                .staged_rows
                .insert(format!("{owner}.0"), deflate(b"unexpected body").unwrap());
            regenerate_versions(&mut extra);
            let error = plan(&extra, &opts).expect_err("unverified body was accepted");
            assert!(
                format!("{error:#}").contains("unmeasured auxiliary asset"),
                "{error:#}"
            );
        }
    }
}
