use super::*;

pub(super) fn extend_wsc_reservation_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    predefined: bool,
) {
    use ibcmd_metadata_model::metadata_model::{
        common::Header, export::write_document, websocket_client::WebSocketClient,
    };
    let version = match profile {
        BootstrapProfile::Platform83 => "2.20",
        BootstrapProfile::Platform85 => "2.21",
    };
    let model = WebSocketClient {
        header: Header {
            uuid: "1e101010-5010-4010-8010-111111111111".into(),
            name: "WscReservationControl".into(),
            ..Default::default()
        },
        predefined,
        auto_connect: false,
        server_url: String::new(),
        user: String::new(),
        password: String::new(),
        headers: Vec::new(),
        use_os_proxy: false,
        use_os_authentication: false,
        timeout: 30,
    };
    append(configuration, "WebSocketClient", &model.header.name);
    files.push((
        source.join("WebSocketClients/WscReservationControl.xml"),
        Arc::new(write_document(&model.to_xml().unwrap(), version).into_bytes()),
    ));
}

#[test]
fn declared_websocket_client_reserves_the_global_consts_name_without_ddl() {
    use ibcmd_restructure::brace::NIL_UUID;
    use ibcmd_restructure::service_cache::{CONSTANTS_GROUP_KIND, DB_NAMES, DB_NAMES_VERSION};
    // The real native core relation is present before every first apply.
    // This generated projection also admits the independent seed planner.
    let core_schema = concat!(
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
    .to_vec();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = |predefined: Option<bool>, physical: bool| {
            let mut input = member_source_input(
                profile,
                false,
                physical.then_some(1),
                physical,
                MemberSource {
                    wsc_const_reservation: predefined,
                    ..Default::default()
                },
            );
            input.schema = core_schema.clone();
            input
        };
        let control = plan(&input(None, false), &opts).unwrap();
        assert_eq!(control.names.max, 52);
        assert_eq!(
            control.names.number_of(NIL_UUID, CONSTANTS_GROUP_KIND),
            None
        );
        assert!(
            !control
                .params
                .iter()
                .any(|row| row.name == DB_NAMES || row.name == DB_NAMES_VERSION)
        );
        for predefined in [false, true] {
            let result = plan(&input(Some(predefined), false), &opts).unwrap();
            assert_eq!(result.names.max, 53, "{profile:?}, predefined={predefined}");
            assert_eq!(
                result.names.number_of(NIL_UUID, CONSTANTS_GROUP_KIND),
                Some(53)
            );
            assert_eq!(result.names.entries.len(), control.names.entries.len() + 1);
            assert_eq!(result.schema, control.schema);
            assert!(result.created_tables.is_empty() && result.initial_rows.is_empty());
            let row = result
                .params
                .iter()
                .find(|row| row.name == DB_NAMES)
                .expect("logical reservation must be published");
            assert_eq!(inflate(&row.bytes).unwrap(), result.names.to_text());
            assert!(result.params.iter().any(|row| row.name == DB_NAMES_VERSION));
        }
        let physical = plan(&input(None, true), &opts).unwrap();
        let combined = plan(&input(Some(false), true), &opts).unwrap();
        assert_eq!(
            combined.names, physical.names,
            "already-reserved name must not move or duplicate"
        );
        assert_eq!(combined.schema, physical.schema);
        assert_eq!(combined.created_tables, physical.created_tables);
    }
}

pub(super) fn extend_other_owned_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let (platform, folder, kind, owner, form) = match profile {
        BootstrapProfile::Platform83 => (
            "8.3.27.2214",
            "Reports",
            "Report",
            "CovErpParityLegacyReport",
            "ReportForm",
        ),
        BootstrapProfile::Platform85 => (
            "8.5.1.1529",
            "DocumentJournals",
            "DocumentJournal",
            "CovNavigationJournal",
            "ListForm",
        ),
    };
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<{kind}>{owner}</{kind}></ChildObjects>"),
        )
        .into_bytes();
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    for relative in [
        format!("{folder}/{owner}.xml"),
        format!("{folder}/{owner}/Forms/{form}.xml"),
    ] {
        files.push((
            source.join(&relative),
            Arc::new(std::fs::read(public.join(relative)).unwrap()),
        ));
    }
}

#[test]
fn closed_graph_resolves_separate_forms_before_service_family_admission() {
    for (profile, kind) in [
        (BootstrapProfile::Platform83, "Report"),
        (BootstrapProfile::Platform85, "DocumentJournal"),
    ] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                other_owned: true,
                registry_cohort: Some(false),
                command_group_cohort: Some(false),
                ..Default::default()
            },
        );
        // Naming the owned descriptor is a prerequisite to the verified
        // registry and service generation for its owner family.
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        );
        if kind == "Report" {
            let result = result.unwrap();
            let owner = descriptor_names(&input, kind).remove(0);
            assert!(result.names.number_of(&owner, "Report").is_none());
            assert!(
                result
                    .asset_rows
                    .iter()
                    .any(|name| name == "2cae2a4f-1d1d-541a-97b0-1fd613e5fbe6.0")
            );
        } else {
            let result = result.unwrap();
            let owner = descriptor_names(&input, kind).remove(0);
            assert!(result.names.number_of(&owner, "DocumentJournal").is_some());
            assert!(
                result
                    .asset_rows
                    .iter()
                    .any(|name| name == "dfca4e7a-ba31-5c1a-9b4f-2b35b0c708c6.0")
            );
        }
        let owner = descriptor_names(&input, kind).remove(0);
        use ibcmd_metadata_model::metadata_model::export::names::owned_groups;
        use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
        let mut tree = parse_row_strict(&inflate(&input.staged_rows[&owner]).unwrap()).unwrap();
        let group = owned_groups(&tree)
            .into_iter()
            .find(|group| group.kind == "Form")
            .unwrap();
        let child = group.members[0].clone();
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut missing = input.clone();
        missing.staged_rows.remove(&child);
        assert!(
            format!("{:#}", plan(&missing, &opts).unwrap_err())
                .contains("lists missing Form descriptor")
        );
        fn duplicate_group(tree: &mut Brace, class: &str, member: &str) -> bool {
            let Brace::List(items) = tree else {
                return false;
            };
            if items.first().and_then(Brace::as_atom) == Some(class) {
                assert_eq!(items[1].as_atom(), Some("1"));
                items[1] = Brace::num(2);
                items.push(Brace::uuid(member));
                return true;
            }
            items
                .iter_mut()
                .any(|value| duplicate_group(value, class, member))
        }
        assert!(duplicate_group(&mut tree, &group.class, &child));
        let mut duplicate = input.clone();
        duplicate
            .staged_rows
            .insert(owner, deflate(&serialize_row(&tree)).unwrap());
        let error = format!("{:#}", plan(&duplicate, &opts).unwrap_err());
        assert!(
            error.contains("duplicate ownership or a cycle")
                || error.contains("more than one metadata owner")
                || error.contains("duplicate owned")
                || error.contains("owned form identity is duplicated"),
            "{error}"
        );
    }
}
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::service_cache::{DB_NAMES, rows};
use std::collections::BTreeSet;

const COLLECTIONS: &[(&str, &str)] = &[
    ("DocumentNumerators", "DocumentNumerator"),
    ("EventSubscriptions", "EventSubscription"),
    ("FunctionalOptionsParameters", "FunctionalOptionsParameter"),
    ("HTTPServices", "HTTPService"),
    ("Interfaces", "Interface"),
    ("SessionParameters", "SessionParameter"),
    ("StyleItems", "StyleItem"),
    ("WebServices", "WebService"),
    ("WebSocketClients", "WebSocketClient"),
    ("XDTOPackages", "XDTOPackage"),
];

fn append(configuration: &mut Vec<u8>, kind: &str, name: &str) {
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<{kind}>{name}</{kind}></ChildObjects>"),
        )
        .into_bytes();
}

pub(super) fn extend_bots(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/Bots"
    ));
    for name in ["CovPredefined_false", "CovTemplate"] {
        let file = format!("{name}.xml");
        append(configuration, "Bot", name);
        files.push((
            source.join("Bots").join(&file),
            Arc::new(std::fs::read(public.join(file)).unwrap()),
        ));
    }
}

#[test]
fn bot_queues_are_allocated_for_each_descriptor_and_do_not_seed_instances() {
    use ibcmd_restructure::service_cache::rows;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let make = |bots| {
                member_source_input(
                    profile,
                    false,
                    mixed.then_some(1),
                    mixed,
                    MemberSource {
                        bots,
                        own_attributes: mixed,
                        ..Default::default()
                    },
                )
            };
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let baseline = plan(&make(false), &opts).unwrap();
            let input = make(true);
            let actual =
                plan(&input, &opts).expect("Bot first apply must create its incoming queue");
            let bot_ids = descriptor_names(&input, "Bot");
            assert_eq!(bot_ids.len(), 2);
            let queue_kind = "EcsBotInQueue";
            let mut numbers = bot_ids
                .iter()
                .map(|id| actual.names.number_of(id, queue_kind).unwrap())
                .collect::<Vec<_>>();
            numbers.sort();
            assert_eq!(numbers[0] + 1, numbers[1]);
            let queues = actual
                .created_tables
                .iter()
                .filter(|table| table.name.starts_with("_EcsBotInQueue"))
                .collect::<Vec<_>>();
            assert_eq!(queues.len(), 2);
            assert_eq!(
                actual.created_tables.len(),
                baseline.created_tables.len() + 2
            );
            assert_eq!(actual.initial_rows, baseline.initial_rows);
            for queue in queues {
                assert_eq!(
                    queue
                        .columns
                        .iter()
                        .map(|col| col.name.to_ascii_lowercase())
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
                assert!(queue.indexes.iter().all(|idx| idx.unique));
            }
            let params = |p: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
                p.params
                    .iter()
                    .filter(|row| row.name.ends_with(".si") && row.name != rows::REGISTRY)
                    .map(|r| (r.name.clone(), inflate(&r.bytes).unwrap()))
                    .collect::<BTreeMap<_, _>>()
            };
            assert_eq!(params(&actual), params(&baseline));
        }
    }
}

pub(super) fn extend_roles(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    for name in ["CovTemplate", "CovObjectRights"] {
        append(configuration, "Role", name);
        let relative = format!("Roles/{name}.xml");
        files.push((
            source.join(&relative),
            Arc::new(std::fs::read(public.join(relative)).unwrap()),
        ));
    }
}

#[test]
fn first_apply_roles_preserve_bound_rights_and_only_change_registry() {
    const ROLE: &str = "795a1a36-2756-58bb-92e0-03dd4fa34e13";
    const READ: &str = "1c87578f-9e09-4ec0-a991-5629c87b1588";
    const VIEW: &str = "aa6448f2-be0f-42ea-ba26-1af7f52b5b65";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = |roles| {
            member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    roles,
                    ..Default::default()
                },
            )
        };
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let control_input = source(false);
        let control = plan(&control_input, &opts).unwrap();
        let mut input = source(true);
        let catalog = descriptor_names(&input, "Catalog").remove(0);
        let row = format!("{ROLE}.0");
        let empty = plan(&input, &opts).unwrap();
        let plain = format!(
            "{{10,{{1,{{{{1,{catalog},0,0}},{{0,{READ},1,{VIEW},1}}}}}},{{0}},4294967295,1,0,4294967295}}"
        );
        let bytes = deflate(plain.as_bytes()).unwrap();
        input.staged_rows.insert(row.clone(), bytes.clone());
        regenerate_versions(&mut input);
        let populated = plan(&input, &opts).unwrap();
        use ibcmd_restructure_engine::restructure::bootstrap::{
            ExistingRootRegistryInput, RootLeafService, project_existing_root_registry,
        };
        let registry = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            plan.params
                .iter()
                .find(|row| row.name == rows::REGISTRY)
                .unwrap()
                .bytes
                .clone()
        };
        let old_registry = registry(&control);
        let new_registry = registry(&populated);
        let forward = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &control_input.staged_rows,
            effective: &input.staged_rows,
            registry: &old_registry,
            profile,
        })
        .unwrap();
        assert_eq!(forward.added.len(), 2);
        assert!(forward.added.iter().any(|change| change.uuid == ROLE
            && change.service == RootLeafService::RoleSecurity { has_body: true }));
        assert!(
            forward
                .added
                .iter()
                .any(|change| change.service == RootLeafService::RoleSecurity { has_body: false })
        );
        assert_eq!(
            inflate(&forward.registry.bytes).unwrap(),
            inflate(&new_registry).unwrap()
        );
        let reverse = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &input.staged_rows,
            effective: &control_input.staged_rows,
            registry: &new_registry,
            profile,
        })
        .unwrap();
        assert_eq!(reverse.removed, forward.added);
        assert_eq!(
            inflate(&reverse.registry.bytes).unwrap(),
            inflate(&old_registry).unwrap()
        );
        let mut versioned_missing = input.clone();
        versioned_missing.staged_rows.remove(&row).unwrap();
        assert!(
            project_existing_root_registry(&ExistingRootRegistryInput {
                before: &versioned_missing.staged_rows,
                effective: &control_input.staged_rows,
                registry: &new_registry,
                profile,
            })
            .is_err()
        );
        assert!(populated.asset_rows.contains(&row));
        assert!(!empty.asset_rows.contains(&row));
        assert_eq!(populated.schema.to_text(), control.schema.to_text());
        assert_eq!(populated.names.to_text(), control.names.to_text());
        assert_eq!(populated.created_tables, control.created_tables);
        assert_eq!(populated.initial_rows, control.initial_rows);
        let params = |p: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            p.params
                .iter()
                .filter(|r| r.name.ends_with(".si") || r.name.eq_ignore_ascii_case(DB_NAMES))
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(params(&populated), params(&empty));
        let mut populated_caches = params(&populated);
        let mut control_caches = params(&control);
        populated_caches.remove(rows::REGISTRY);
        control_caches.remove(rows::REGISTRY);
        assert_eq!(populated_caches, control_caches);
        for bad in [
            plain.replace(&catalog, "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"),
            plain.replace(READ, "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"),
            plain.replace(VIEW, READ),
            plain.replace(",0,0}", ",0,2}"),
        ] {
            assert_ne!(bad, plain);
            let mut invalid = input.clone();
            invalid
                .staged_rows
                .insert(row.clone(), deflate(bad.as_bytes()).unwrap());
            assert!(plan(&invalid, &opts).is_err(), "accepted {bad}");
            assert!(
                project_existing_root_registry(&ExistingRootRegistryInput {
                    before: &control_input.staged_rows,
                    effective: &invalid.staged_rows,
                    registry: &old_registry,
                    profile,
                })
                .is_err()
            );
        }
    }
}

#[test]
fn ordered_defaults_bind_the_redundant_identity_and_only_mask_their_two_fields() {
    use ibcmd_metadata_model::metadata_model::root::export::{
        ConfigurationTextPropertiesLayout as Root, configuration_default_role_ids,
    };
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    use ibcmd_restructure::schema::configuration_root::ConfigurationDefaultRolesLayout as Layout;
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingRootRegistryInput, project_existing_root_registry,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                roles: true,
                ..Default::default()
            },
        );
        let roles = descriptor_names(&original, "Role");
        assert_eq!(roles.len(), 2);
        let root = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
            &original.staged_rows["root"],
        )
        .unwrap();
        let tree = parse_row_strict(&inflate(&original.staged_rows[&root]).unwrap()).unwrap();
        let edit = |ids: &[String], first: &str, extra: bool| {
            let mut tree = tree.clone();
            let mut tuple = &mut tree;
            for slot in Root::PROPERTIES_PATH {
                tuple = &mut tuple.as_list_mut().unwrap()[slot];
            }
            let tuple = tuple.as_list_mut().unwrap();
            tuple[Layout::FIRST_ROLE] = Brace::uuid(first);
            let mut refs = vec![Brace::atom(Layout::LIST_TAG), Brace::atom(ids.len())];
            refs.extend(ids.iter().map(|id| {
                Brace::list(vec![
                    Brace::str(Layout::REFERENCE_MARKER),
                    Brace::uuid(Layout::REFERENCE_CLASS_ID),
                    Brace::list(vec![Brace::atom(Layout::TARGET_TAG), Brace::uuid(id)]),
                ])
            }));
            tuple[Layout::REFERENCES] = Brace::list(refs);
            if extra {
                tuple[Root::VERSION] = Brace::str("different root version");
            }
            tree
        };
        let reversed = roles.iter().rev().cloned().collect::<Vec<_>>();
        let a = edit(&roles, &roles[0], false);
        let b = edit(&reversed, &reversed[0], false);
        assert_eq!(configuration_default_role_ids(&a).unwrap(), roles);
        assert_eq!(configuration_default_role_ids(&b).unwrap(), reversed);
        assert!(configuration_default_role_ids(&edit(&roles, &roles[1], false)).is_err());
        assert!(
            configuration_default_role_ids(&edit(
                &[roles[0].clone(), roles[0].clone()],
                &roles[0],
                false
            ))
            .is_err()
        );
        let dangling = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_owned();
        assert!(
            configuration_default_role_ids(&edit(
                std::slice::from_ref(&dangling),
                &dangling,
                false
            ))
            .is_err()
        );
        let mut before = original.clone();
        before
            .staged_rows
            .insert(root.clone(), deflate(&serialize_row(&a)).unwrap());
        let mut after = original.clone();
        after
            .staged_rows
            .insert(root.clone(), deflate(&serialize_row(&b)).unwrap());
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let first = plan(&before, &options).unwrap();
        let registry = &first
            .params
            .iter()
            .find(|row| row.name == rows::REGISTRY)
            .unwrap()
            .bytes;
        let exact = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &after.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        assert!(exact.root_nonmembership_changed && !exact.other_root_nonmembership_changed);
        let defaults = exact.default_roles.unwrap();
        assert_eq!(defaults.before, roles);
        assert_eq!(defaults.after, reversed);
        assert!(exact.added.is_empty() && exact.removed.is_empty() && exact.modified.is_empty());
        assert_eq!(&exact.registry.bytes, registry);
        after.staged_rows.insert(
            root,
            deflate(&serialize_row(&edit(&reversed, &reversed[0], true))).unwrap(),
        );
        let mixed = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &after.staged_rows,
            registry,
            profile,
        })
        .unwrap();
        assert!(mixed.root_nonmembership_changed && mixed.other_root_nonmembership_changed);
        assert_eq!(mixed.default_roles.unwrap(), defaults);
    }
}

pub(super) fn extend_styles(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    for (folder, kind, name) in [
        ("Styles", "Style", "CovTemplate"),
        ("Styles", "Style", "CovErpParityStyle"),
        ("StyleItems", "StyleItem", "CovStyleColorTomato"),
    ] {
        append(configuration, kind, name);
        let relative = format!("{folder}/{name}.xml");
        files.push((
            source.join(&relative),
            Arc::new(std::fs::read(public.join(relative)).unwrap()),
        ));
    }
}

#[test]
fn first_apply_style_bodies_are_typed_and_have_no_additional_service_cache() {
    const STYLE: &str = "c5303380-eb13-5fd9-9c2d-021e4d6c7df9";
    const ITEM: &str = "b511cb06-1e6a-5e97-8da3-b7cff16140e5";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = |styles| {
            member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    styles,
                    ..Default::default()
                },
            )
        };
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let control = plan(&source(false), &opts).unwrap();
        let mut input = source(true);
        // Actual reference shapes: native 27/85 direct, web & standard/custom
        // references, font mask 62, border and a custom key, plus 85 brand.
        let plain = if profile == BootstrapProfile::Platform83 {
            format!(
                "{{1,6,{{{{-1}},0,{{3,2,{{119}}}}}},{{{{-3}},0,{{3,3,{{0,{ITEM}}}}}}},{{{{-7}},0,{{3,3,{{-1}}}}}},{{{{-20}},1,{{7,2,62,{{-31}},120,700,1,0,1,1,100}}}},{{{{-18}},2,{{3,1,{{-18}},0,0,0}}}},{{{{0,{ITEM}}},0,{{3,0,{{5649426}}}}}}}}"
            )
        } else {
            format!(
                "{{2,6,{{{{-1}},0,{{4,2,{{119}},2}}}},{{{{-3}},0,{{4,3,{{0,{ITEM}}},3}}}},{{{{-7}},0,{{4,3,{{-1}},3}}}},{{{{-20}},1,{{8,2,62,{{-31}},120,700,1,0,1,1,100}}}},{{{{-18}},2,{{3,1,{{-18}},0,0,0}}}},{{{{0,{ITEM}}},0,{{4,0,{{5649426}},0}}}},{{1,{{0,{{4,0,{{3412651}},0}}}}}}}}"
            )
        };
        let row = format!("{STYLE}.0");
        let empty = plan(&input, &opts).unwrap();
        input
            .staged_rows
            .insert(row.clone(), deflate(plain.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let populated = plan(&input, &opts).unwrap();
        assert!(populated.asset_rows.contains(&row));
        assert!(!empty.asset_rows.contains(&row));
        assert_eq!(populated.schema.to_text(), control.schema.to_text());
        assert_eq!(populated.names.to_text(), control.names.to_text());
        assert_eq!(populated.created_tables, control.created_tables);
        assert_eq!(populated.initial_rows, control.initial_rows);
        let params = |p: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            p.params
                .iter()
                .filter(|r| r.name.ends_with(".si") || r.name.eq_ignore_ascii_case(DB_NAMES))
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(params(&populated), params(&empty));
        let mut populated_caches = params(&populated);
        let mut control_caches = params(&control);
        populated_caches.remove(rows::REGISTRY);
        control_caches.remove(rows::REGISTRY);
        assert_eq!(populated_caches, control_caches);
        let registry = populated
            .params
            .iter()
            .find(|r| r.name == rows::REGISTRY)
            .unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
        assert!(
            registry
                .records
                .iter()
                .any(|r| r.uuid == STYLE && r.name == "CovErpParityStyle")
        );
        for bad in [
            plain.replace("119", "999999"),
            plain.replace(ITEM, STYLE),
            plain.replace("{-31}", "{-1}"),
            plain.replace("120,700", "120,weight"),
            plain.replace("1,0,1,1,100", "1,2,1,1,100"),
            plain.replace("},0,{", "},2,{"),
        ] {
            assert_ne!(bad, plain);
            let mut invalid = input.clone();
            invalid
                .staged_rows
                .insert(row.clone(), deflate(bad.as_bytes()).unwrap());
            assert!(plan(&invalid, &opts).is_err(), "accepted {bad}");
        }
        let mut wrong_suffix = input.clone();
        wrong_suffix
            .staged_rows
            .insert(format!("{STYLE}.1"), deflate(b"{0}").unwrap());
        regenerate_versions(&mut wrong_suffix);
        assert!(plan(&wrong_suffix, &opts).is_err());
    }
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mixed: bool,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    let mut document = std::fs::read_to_string(public.join("Documents/CovTemplate.xml")).unwrap();
    let model = MetadataXml::parse(document.as_bytes()).unwrap();
    let object = model.object().unwrap();
    document = document.replace("CovTemplate", "CovRecorder").replace(
        object.attr("uuid").unwrap(),
        &Uuid::from_u128(0xfed000).to_string(),
    );
    for (index, child) in object
        .child("InternalInfo")
        .unwrap()
        .children
        .iter()
        .flat_map(|generated| &generated.children)
        .enumerate()
    {
        document = document.replace(
            &child.text,
            &Uuid::from_u128(0xfed100 + index as u128).to_string(),
        );
    }
    files.push((
        source.join("Documents/CovRecorder.xml"),
        Arc::new(document.into_bytes()),
    ));
    append(configuration, "Document", "CovRecorder");
    let (_, module) = files
        .iter()
        .find(|(path, _)| path.ends_with("CommonModules/ФайловаяБазаПроверка.xml"))
        .unwrap();
    let mut module = String::from_utf8(module.as_ref().clone()).unwrap();
    let model = MetadataXml::parse(module.as_bytes()).unwrap();
    module = module
        .replace("ФайловаяБазаПроверка", "CovHandlers")
        .replace(
            model.object().unwrap().attr("uuid").unwrap(),
            &Uuid::from_u128(0xfed001).to_string(),
        )
        .replace("<Server>false</Server>", "<Server>true</Server>");
    files.push((
        source.join("CommonModules/CovHandlers.xml"),
        Arc::new(module.into_bytes()),
    ));
    append(configuration, "CommonModule", "CovHandlers");
    if !mixed {
        return;
    }
    let mut collections = COLLECTIONS.to_vec();
    if profile == BootstrapProfile::Platform85 {
        collections.push(("PaletteColors", "PaletteColor"));
    }
    for (folder, kind) in collections {
        let mut entries = std::fs::read_dir(public.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect::<Vec<_>>();
        entries.sort();
        for path in entries {
            let bytes = std::fs::read(&path).unwrap();
            let model = MetadataXml::parse(&bytes).unwrap();
            let object = model.object().unwrap();
            let properties = object.child("Properties").unwrap();
            if kind == "EventSubscription"
                && (properties.child_text("Handler")
                    != Some("CommonModule.CovHandlers.CovSubscription")
                    || !properties.child("Source").is_some_and(|node| {
                        node.children.len() == 1
                            && node.children[0].text == "cfg:DocumentObject.CovRecorder"
                    }))
            {
                continue;
            }
            let name = properties.child_text("Name").unwrap();
            assert_eq!(path.file_stem().unwrap().to_str().unwrap(), name);
            append(configuration, kind, name);
            files.push((
                source.join(folder).join(path.file_name().unwrap()),
                Arc::new(bytes),
            ));
        }
    }
}

fn cohort(profile: BootstrapProfile, mixed: bool) -> BootstrapInput {
    let mut input = member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            registry_cohort: Some(mixed),
            common_form: true,
            common_resources: Some(common_resources::Case::Mixed),
            ..Default::default()
        },
    );
    input.schema = super::websocket_clients::core_schema();
    input
}

#[test]
fn measured_descriptor_only_roots_change_registry_and_no_other_native_cache() {
    let mut refused = Vec::new();
    for (profile, count) in [
        (BootstrapProfile::Platform83, 35),
        (BootstrapProfile::Platform85, 38),
    ] {
        let control = cohort(profile, false);
        let mixed = cohort(profile, true);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let control = plan(&control, &options).unwrap();
        let mixed = match plan(&mixed, &options) {
            Ok(plan) => plan,
            Err(error) => {
                refused.push(format!("{profile:?}: {error:#}"));
                continue;
            }
        };
        assert_eq!(mixed.schema.to_text(), control.schema.to_text());
        assert_eq!(mixed.names.to_text(), control.names.to_text());
        assert_eq!(mixed.created_tables, control.created_tables);
        assert_eq!(mixed.initial_rows, control.initial_rows);
        assert!(control.existing_initial_rows.is_empty());
        let [websocket] = mixed.existing_initial_rows.as_slice() else {
            panic!("mixed public fixture includes one predefined WebSocket client");
        };
        assert_eq!(websocket.table(), "_WebSocketClients");
        assert_eq!(websocket.rows().len(), 1);
        let payloads = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| -> BTreeMap<String,Vec<u8>> { plan.params.iter().filter(|row| row.name.ends_with(".si") || row.name.eq_ignore_ascii_case(DB_NAMES)).map(|row| (row.name.clone(), inflate(&row.bytes).unwrap())).collect() };
        let mut first = payloads(&control);
        let mut second = payloads(&mixed);
        let before =
            ibcmd_restructure_engine::si::parse(&first.remove(rows::REGISTRY).unwrap()).unwrap();
        let after =
            ibcmd_restructure_engine::si::parse(&second.remove(rows::REGISTRY).unwrap()).unwrap();
        assert_eq!(first, second);
        assert_eq!(after.records.len(), before.records.len() + count);
        let starting = before
            .records
            .iter()
            .map(|record| record.uuid.as_str())
            .collect::<BTreeSet<_>>();
        let added = after
            .records
            .iter()
            .filter(|record| !starting.contains(record.uuid.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(added.len(), count);
        assert!(
            added
                .iter()
                .all(|record| record.parent == after.records[0].uuid)
        );
        let a = before
            .records
            .iter()
            .map(|record| (&record.uuid, &record.name, &before.classes[record.kind]))
            .collect::<Vec<_>>();
        let b = after
            .records
            .iter()
            .filter(|record| starting.contains(record.uuid.as_str()))
            .map(|record| (&record.uuid, &record.name, &after.classes[record.kind]))
            .collect::<Vec<_>>();
        assert_eq!(a, b);
    }
    assert!(
        refused.is_empty(),
        "measured descriptor-only roots refused: {refused:?}"
    );
}

#[test]
fn existing_root_registry_binds_complete_cohort_and_explicit_runtime_side_effects() {
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingRootRegistryInput, RootLeafService, project_existing_root_registry,
    };
    for (profile, count) in [
        (BootstrapProfile::Platform83, 35),
        (BootstrapProfile::Platform85, 38),
    ] {
        let before = cohort(profile, false);
        let after = cohort(profile, true);
        // A Role-target inventory on the same complete graph must also
        // recognize current root PaletteColor membership (its collection
        // is in the shared nested collection table, not ROOT_COLLECTIONS).
        ibcmd_restructure_engine::restructure::bootstrap::ExistingRoleRightsInventory::from_effective(&after.staged_rows, profile).unwrap();
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let old = plan(&before, &options).unwrap();
        let new = plan(&after, &options).unwrap();
        let registry = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            plan.params
                .iter()
                .find(|row| row.name == rows::REGISTRY)
                .unwrap()
                .bytes
                .clone()
        };
        let old_registry = registry(&old);
        let new_registry = registry(&new);
        let forward = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &after.staged_rows,
            registry: &old_registry,
            profile,
        })
        .expect("closed descriptor-only cohort must project the registry");
        assert_eq!(forward.added.len(), count);
        assert!(forward.removed.is_empty());
        assert!(!forward.root_nonmembership_changed);
        assert_eq!(
            inflate(&forward.registry.bytes).unwrap(),
            inflate(&new_registry).unwrap()
        );
        assert_eq!(
            forward
                .added
                .iter()
                .filter(|item| matches!(
                    item.service,
                    RootLeafService::WebSocketRuntime { predefined: true }
                ))
                .count(),
            1
        );
        assert!(
            forward
                .added
                .iter()
                .all(|item| !matches!(item.service, RootLeafService::RoleSecurity { .. }))
        );
        let reverse = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &after.staged_rows,
            effective: &before.staged_rows,
            registry: &new_registry,
            profile,
        })
        .unwrap();
        assert_eq!(reverse.removed, forward.added);
        assert!(reverse.added.is_empty());
        assert!(!reverse.root_nonmembership_changed);
        assert_eq!(
            inflate(&reverse.registry.bytes).unwrap(),
            inflate(&old_registry).unwrap()
        );

        // A concurrent Configuration property edit is explicitly reported;
        // its semantics cannot be silently hidden by a membership-only plan.
        use ibcmd_metadata_model::metadata_model::root::export::ConfigurationTextPropertiesLayout as Layout;
        use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
        let mut property = after.clone();
        let root_uuid = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
            &property.staged_rows["root"],
        )
        .unwrap();
        let mut tree =
            parse_row_strict(&inflate(&property.staged_rows[&root_uuid]).unwrap()).unwrap();
        let mut fields = &mut tree;
        for slot in Layout::PROPERTIES_PATH {
            fields = &mut fields.as_list_mut().unwrap()[slot];
        }
        fields.as_list_mut().unwrap()[Layout::VERSION] = Brace::str("separate root change");
        property
            .staged_rows
            .insert(root_uuid, deflate(&serialize_row(&tree)).unwrap());
        let changed = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before.staged_rows,
            effective: &property.staged_rows,
            registry: &old_registry,
            profile,
        })
        .unwrap();
        assert!(changed.root_nonmembership_changed);
        assert_eq!(
            inflate(&changed.registry.bytes).unwrap(),
            inflate(&new_registry).unwrap()
        );

        let owner = descriptor_names(&after, "DocumentNumerator").remove(0);
        let mut extra_body = after.clone();
        extra_body
            .staged_rows
            .insert(format!("{owner}.0"), deflate(b"{0}").unwrap());
        assert!(
            project_existing_root_registry(&ExistingRootRegistryInput {
                before: &before.staged_rows,
                effective: &extra_body.staged_rows,
                registry: &old_registry,
                profile,
            })
            .is_err()
        );
        regenerate_versions(&mut extra_body);
        assert!(
            project_existing_root_registry(&ExistingRootRegistryInput {
                before: &before.staged_rows,
                effective: &extra_body.staged_rows,
                registry: &old_registry,
                profile,
            })
            .is_err()
        );

        let clear = inflate(&new_registry).unwrap();
        let main = ibcmd_restructure_engine::si::parse(&clear).unwrap();
        let record = &main.records[main.index_of(&owner).unwrap()];
        let mut stale = clear.clone();
        let replacement = std::str::from_utf8(&clear[record.start..record.end])
            .unwrap()
            .replace(
                &format!("\"{}\"", record.name),
                "\"IncorrectRegistryRecord\"",
            );
        stale.splice(record.start..record.end, replacement.bytes());
        assert!(
            project_existing_root_registry(&ExistingRootRegistryInput {
                before: &after.staged_rows,
                effective: &before.staged_rows,
                registry: &deflate(&stale).unwrap(),
                profile,
            })
            .is_err()
        );
    }
}

#[test]
fn registry_only_owners_refuse_extra_fields_assets_and_competing_names() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = cohort(profile, true);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        plan(&original, &options).unwrap();
        let numerators = descriptor_names(&original, "DocumentNumerator");
        assert_eq!(numerators.len(), 5);
        for owner in numerators.iter().take(2) {
            let mut input = original.clone();
            let mut tree = parse_row_strict(&inflate(&input.staged_rows[owner]).unwrap()).unwrap();
            let Brace::List(items) = &mut tree else {
                panic!("expected descriptor tuple")
            };
            items.push(Brace::num(123));
            input
                .staged_rows
                .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
            let before = input.staged_rows.clone();
            assert!(
                plan(&input, &options).is_err(),
                "{profile:?}: extra field accepted"
            );
            assert_eq!(input.staged_rows, before);
        }
        let mut input = original.clone();
        let owner = descriptor_names(&input, "HTTPService").remove(0);
        let module = ibcmd_module_blob::pack_module_blob_bytes_base_free(
            b"Procedure Probe()\nEndProcedure\n",
            None,
        )
        .unwrap()
        .blob;
        input.staged_rows.insert(format!("{owner}.0"), module);
        regenerate_versions(&mut input);
        let error = plan(&input, &options).unwrap_err();
        assert!(format!("{error:#}").contains("unmeasured auxiliary asset"));
        let mut input = original.clone();
        let (to, from) = (&numerators[0], &numerators[1]);
        let name = |owner: &str| {
            let tree = parse_row_strict(&inflate(&original.staged_rows[owner]).unwrap()).unwrap();
            ibcmd_metadata_model::metadata_model::export::object_names("DocumentNumerator", &tree)
                .unwrap()
                .full_name
                .strip_prefix("DocumentNumerator.")
                .unwrap()
                .to_owned()
        };
        let duplicate = String::from_utf8(inflate(&input.staged_rows[from]).unwrap())
            .unwrap()
            .replace(&format!("\"{}\"", name(from)), &format!("\"{}\"", name(to)));
        input
            .staged_rows
            .insert(from.clone(), deflate(duplicate.as_bytes()).unwrap());
        let error = plan(&input, &options).unwrap_err();
        assert!(format!("{error:#}").contains("ambiguous logical metadata name"));
    }
}
