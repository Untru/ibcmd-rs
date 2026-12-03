use super::*;
use ibcmd_metadata_model::metadata_model::{export::object_names, xml::MetadataXml};
use ibcmd_restructure::{brace::parse_row_strict, service_cache::rows};
use ibcmd_restructure_engine::restructure::caches::{
    root::{collections, kind_of_class},
    type_index::TypeIndex,
    type_sets::TypeSets,
};

const FAMILIES: &[(&str, &str)] = &[
    ("DefinedTypes", "DefinedType"),
    ("SettingsStorages", "SettingsStorage"),
    ("WSReferences", "WSReference"),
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
    let template = std::fs::read_to_string(public.join("Catalogs/CovTemplate.xml")).unwrap();
    let model = MetadataXml::parse(template.as_bytes()).unwrap();
    let object = model.object().unwrap();
    for (index, name) in [
        "CovNetworkAlpha",
        "CovNetworkBeta",
        "CovNetworkGamma",
        "CovOwnedProducts",
    ]
    .into_iter()
    .enumerate()
    {
        let base = 0xfad000 + index as u128 * 32;
        let mut xml = template.replace("CovTemplate", name).replace(
            object.attr("uuid").unwrap(),
            &Uuid::from_u128(base).to_string(),
        );
        for (offset, child) in object
            .child("InternalInfo")
            .unwrap()
            .children
            .iter()
            .flat_map(|generated| &generated.children)
            .enumerate()
        {
            xml = xml.replace(
                &child.text,
                &Uuid::from_u128(base + offset as u128 + 1).to_string(),
            );
        }
        append(configuration, "Catalog", name);
        files.push((
            source.join("Catalogs").join(format!("{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    if !mixed {
        return;
    }
    for (folder, kind) in FAMILIES {
        let mut entries = std::fs::read_dir(public.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect::<Vec<_>>();
        entries.sort();
        for path in entries {
            let data = std::fs::read(&path).unwrap();
            append(
                configuration,
                kind,
                path.file_stem().unwrap().to_str().unwrap(),
            );
            files.push((
                source.join(folder).join(path.file_name().unwrap()),
                Arc::new(data),
            ));
        }
    }
}

fn cohort(profile: BootstrapProfile, mixed: bool) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            generated_type_cohort: Some(mixed),
            common_form: true,
            ..Default::default()
        },
    )
}

pub(super) fn extend_standalone(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    family: &str,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    if family == "ExternalDataSourceNested" {
        // Existing compact clean-room matrix fixture, no private config.
        let matrix =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/eds-matrix");
        let version = if profile == BootstrapProfile::Platform83 {
            "2.20"
        } else {
            "2.21"
        };
        let owner = "ВнешнийИсточникДанных1";
        append(configuration, "ExternalDataSource", owner);
        for (name, path) in [
            ("root", format!("ExternalDataSources/{owner}.xml")),
            (
                "table",
                format!("ExternalDataSources/{owner}/Tables/Таблица1.xml"),
            ),
            (
                "cube",
                format!("ExternalDataSources/{owner}/Cubes/Куб1.xml"),
            ),
            (
                "dimension",
                format!(
                    "ExternalDataSources/{owner}/Cubes/Куб1/DimensionTables/ТаблицаИзмерения1.xml"
                ),
            ),
        ] {
            let xml = std::fs::read_to_string(matrix.join(format!("{name}.xml")))
                .unwrap()
                .replace("version=\"2.20\"", &format!("version=\"{version}\""));
            files.push((source.join(path), Arc::new(xml.into_bytes())));
        }
        return;
    }
    if matches!(family, "IntegrationService" | "IntegrationServiceMultiple") {
        let relative = "IntegrationServices/CovTemplate.xml";
        append(configuration, "IntegrationService", "CovTemplate");
        files.push((
            source.join(relative),
            Arc::new(std::fs::read(public.join(relative)).unwrap()),
        ));
        if family == "IntegrationServiceMultiple" {
            let original = std::fs::read_to_string(public.join(relative)).unwrap();
            let model = MetadataXml::parse(original.as_bytes()).unwrap();
            let object = model.object().unwrap();
            for (offset, name) in ["CovIntegrationPeer", "CovIntegrationThird"]
                .into_iter()
                .enumerate()
            {
                let base = 0x817ee00 + (offset as u128) * 16;
                let mut duplicate = original.replace("CovTemplate", name).replace(
                    object.attr("uuid").unwrap(),
                    &Uuid::from_u128(base).to_string(),
                );
                for (index, node) in object
                    .child("InternalInfo")
                    .unwrap()
                    .children
                    .iter()
                    .flat_map(|entry| &entry.children)
                    .enumerate()
                {
                    duplicate = duplicate.replace(
                        &node.text,
                        &Uuid::from_u128(base + 1 + index as u128).to_string(),
                    );
                }
                append(configuration, "IntegrationService", name);
                files.push((
                    source.join(format!("IntegrationServices/{name}.xml")),
                    Arc::new(duplicate.into_bytes()),
                ));
            }
        }
        return;
    }
    if matches!(
        family,
        "ExternalDataSource" | "ExternalDataSourceMultiple" | "ExternalDataSourceFunction"
    ) {
        let original =
            std::fs::read_to_string(public.join("ExternalDataSources/CovTemplate.xml")).unwrap();
        if matches!(family, "ExternalDataSource" | "ExternalDataSourceFunction") {
            append(configuration, "ExternalDataSource", "CovTemplate");
            let original = if family == "ExternalDataSourceFunction" {
                original.replace("<ChildObjects/>", r#"<ChildObjects><Function uuid="a0000000-0000-4000-8000-000000000817"><Properties><Name>ProbeFunction</Name><Synonym/><Comment/><ReturnValue>false</ReturnValue><Type><v8:Type>xs:boolean</v8:Type></Type><ExpressionInDataSource/></Properties></Function></ChildObjects>"#)
            } else {
                original
            };
            files.push((
                source.join("ExternalDataSources/CovTemplate.xml"),
                Arc::new(original.into_bytes()),
            ));
        } else {
            let model = MetadataXml::parse(original.as_bytes()).unwrap();
            let object = model.object().unwrap();
            let mut identities = vec![object.attr("uuid").unwrap()];
            for member in object
                .child("InternalInfo")
                .unwrap()
                .children_named("GeneratedType")
            {
                identities.extend([
                    member.child_text("TypeId").unwrap(),
                    member.child_text("ValueId").unwrap(),
                ]);
            }
            for index in 0..12u128 {
                let name = format!("CovExternalProbe{index:02}");
                let base = ((0x9010_0000 + index * 17) << 96) | 0x817e000;
                let mut xml = original.replace("CovTemplate", &name).replace(
                    "<DataLockControlMode>Automatic</DataLockControlMode>",
                    &format!(
                        "<DataLockControlMode>{}</DataLockControlMode>",
                        ["Automatic", "Managed", "AutomaticAndManaged"][index as usize % 3]
                    ),
                );
                for (offset, id) in identities.iter().enumerate() {
                    xml = xml.replace(id, &Uuid::from_u128(base + offset as u128).to_string());
                }
                append(configuration, "ExternalDataSource", &name);
                files.push((
                    source.join(format!("ExternalDataSources/{name}.xml")),
                    Arc::new(xml.into_bytes()),
                ));
            }
        }
        return;
    }
    for (folder, kind) in FAMILIES {
        if family != "all" && *kind != family {
            continue;
        }
        let mut entries = std::fs::read_dir(public.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect::<Vec<_>>();
        entries.sort();
        for path in entries {
            let xml = std::fs::read_to_string(&path).unwrap();
            if *kind == "DefinedType" && xml.contains("<v8:Type>cfg:") {
                continue;
            }
            append(
                configuration,
                kind,
                path.file_stem().unwrap().to_str().unwrap(),
            );
            files.push((
                source.join(folder).join(path.file_name().unwrap()),
                Arc::new(xml.into_bytes()),
            ));
        }
    }
}

#[test]
fn initial_external_source_inline_function_enters_complete_native_registry() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let stage = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                generated_type_standalone: Some("ExternalDataSourceFunction"),
                ..Default::default()
            },
        );
        let baseline = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                generated_type_standalone: Some("ExternalDataSource"),
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let actual = plan(&stage, &opts).unwrap();
        let empty = plan(&baseline, &opts).unwrap();
        let cached = |result: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan,
                      name: &str| {
            inflate(&result.params.iter().find(|r| r.name == name).unwrap().bytes).unwrap()
        };
        let registry = String::from_utf8(cached(&actual, rows::REGISTRY)).unwrap();
        let id = descriptor_names(&stage, "ExternalDataSource")[0].clone();
        assert!(registry.contains("a98a108a-49a0-4dcf-bfd0-aa4b89eeb3f5"));
        assert!(registry.contains(&format!("a0000000-0000-4000-8000-000000000817,{id}")));
        assert!(registry.contains("\"ProbeFunction\""));
        for name in [
            rows::TYPE_INDEX,
            rows::TYPE_SETS,
            rows::NAMES_TABLES,
            rows::HELP_PROPS,
            rows::XDTO,
            "DBNames",
        ] {
            assert_eq!(
                cached(&actual, name),
                cached(&empty, name),
                "{profile:?}: {name}"
            );
        }
    }
}

#[test]
fn initial_nested_external_source_matches_native_virtual_relations_and_cache_shapes() {
    use ibcmd_restructure::schema::{
        external_data_source_child_layout as eds, external_data_source_layout as e,
    };
    use ibcmd_restructure_engine::restructure::caches::{
        help_props::HelpProps, names_tables::NamesTables, xdto_types::XdtoModel,
    };
    let owner = "35f0f3eb-6bc6-455e-8200-2a8c1664122b";
    let table = "87f7ae12-3120-4257-92a1-11beacd7b790";
    let cube = "959bb0a7-39af-49f7-97cd-b9702bcf6cf0";
    let dim = "79581bb0-b72d-43bb-b988-8f45c602139a";
    let expected_edb = r#"{1,{0,{3,{"EDBT53","N",53,"",{1,{"_Поле1",1,{1,{"S",2147483658,0,"",0}},"Test",0}},{0},{0},1,"S",{0},{0},"Test",0,0},{"EDBT55","N",55,"",{2,{"_Измерение1",1,{1,{"S",2147484648,0,"EDBT54",3}},"Dimension:0:0:Test:0:[MEMBER_UNIQUE_NAME]:StringType:0:1",0},{"_Ресурс1",1,{1,{"S",2147483658,0,"",0}},"Measure:Test:StringType:0",0}},{0},{0},1,"S",{0},{0},"Test",0,0},{"EDBT54","N",54,"",{3,{"_Поле1",1,{1,{"S",2147483658,0,"",0}},"Dimension:0:0:Test:0:Test:StringType:3:1",0},{"_MEMBER_UNIQUE_NAME",1,{1,{"S",2147484648,0,"EDBT54",2}},"Dimension:0:0:Test:0:[MEMBER_UNIQUE_NAME]:StringType:0:1",0},{"_PARENT_UNIQUE_NAME",1,{1,{"S",2147484648,0,"EDBT54",3}},"Dimension:0:0:Test:0:[PARENT_UNIQUE_NAME]:StringType:2:1",0}},{0},{0},1,"S",{0},{0},"Test+Test",0,0}}}}"#;
    let expected_edb = ibcmd_restructure::brace::serialize_row(
        &parse_row_strict(expected_edb.as_bytes()).unwrap(),
    );
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let stage = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                generated_type_standalone: Some("ExternalDataSourceNested"),
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let result = plan(&stage, &opts).unwrap();
        assert_eq!(result.created_tables.len(), 1); // only _ExtDataSrcPrms, never EDBT
        for (id, n) in [(table, 53), (dim, 54), (cube, 55)] {
            assert_eq!(
                result.names.number_of(id, e::VIRTUAL_TABLE_KIND),
                Some(n),
                "{profile:?}: {id} in {:?}",
                result.names.entries
            );
        }
        assert_eq!(
            result
                .names
                .number_of(ibcmd_restructure::brace::NIL_UUID, e::PARAMETERS_TABLE_KIND),
            Some(56)
        );
        let owner_file = format!("{}{owner}_{}", e::FILE_OWNER_PREFIX, Uuid::nil());
        assert_eq!(
            inflate(
                &result
                    .files
                    .iter()
                    .find(|r| r.name == owner_file)
                    .unwrap()
                    .bytes
            )
            .unwrap(),
            expected_edb
        );
        let cache = |name: &str| {
            inflate(&result.params.iter().find(|r| r.name == name).unwrap().bytes).unwrap()
        };
        let types = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
        for (class, id, codes) in [
            (eds::ROOT_TABLES_COLLECTION, table, vec![5, 4, 2, 3, 7]),
            (eds::ROOT_CUBES_COLLECTION, cube, vec![3, 2, 0, 1, 4, 6]),
            (eds::CUBE_DIMENSION_TABLES_COLLECTION, dim, vec![2, 1, 0]),
        ] {
            let entry = &types
                .sections
                .iter()
                .find(|s| s.class == class)
                .unwrap()
                .entries[0];
            assert_eq!(entry.object, id);
            assert_eq!(
                entry.types.iter().map(|s| s.index).collect::<Vec<_>>(),
                codes
            );
        }
        let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
        assert_eq!(
            names
                .entries
                .iter()
                .map(|v| v.object.as_str())
                .collect::<Vec<_>>(),
            vec![table, cube, dim]
        );
        let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
        assert_eq!(
            help.entries
                .iter()
                .find(|entry| entry.key == dim)
                .unwrap()
                .props[0]
                .0,
            "3"
        );
        let model = XdtoModel::parse(&cache(rows::XDTO)).unwrap();
        assert_eq!(model.xml.matches("<objectType").count(), 8);
        assert!(model.xml.contains(
            "ExternalDataSourceCubeDimensionTableRef.ВнешнийИсточникДанных1.Куб1.ТаблицаИзмерения1"
        ));
        let mut invalid = stage.clone();
        invalid
            .staged_rows
            .insert(format!("{table}.999"), deflate(b"unclassified").unwrap());
        regenerate_versions(&mut invalid);
        assert!(plan(&invalid, &opts).is_err());
    }
}

#[test]
fn empty_integration_service_publishes_three_native_relations_and_manager_type() {
    // Complete schema records from the generated native combined Coverage
    // postimages, independently matched on both profiles and locales. Only
    // the allocated name/number changes in these records.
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
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for mixed in [false, true] {
            let input = |integration: bool| {
                member_source_input(
                    profile,
                    false,
                    mixed.then_some(1),
                    mixed,
                    MemberSource {
                        own_attributes: mixed,
                        registry_cohort: mixed.then_some(false),
                        document_journals: mixed.then_some(document_journals::Mode::Plain),
                        bots: mixed,
                        generated_type_standalone: integration.then_some("IntegrationService"),
                        ..Default::default()
                    },
                )
            };
            let control = plan(&input(false), &options).unwrap();
            let stage = input(true);
            let result = match plan(&stage, &options) {
                Ok(result) => result,
                Err(error) => {
                    refused.push(format!("{profile:?}/{mixed}: {error:#}"));
                    continue;
                }
            };
            let ids = descriptor_names(&stage, "IntegrationService");
            assert_eq!(ids.len(), 1);
            let id = &ids[0];
            let descriptor = parse_row_strict(&inflate(&stage.staged_rows[id]).unwrap()).unwrap();
            let names = object_names("IntegrationService", &descriptor).unwrap();
            assert_eq!(names.types.len(), 1);
            let mut positions = Vec::new();
            let mut numbers = Vec::new();
            for (kind, layout) in layouts {
                let number = result
                    .names
                    .number_of(id, kind)
                    .expect("owner-specific allocated relation");
                let name = format!("{kind}{number}");
                let position = result.schema.position(&name).unwrap();
                let expected = parse_row_strict(
                    layout
                        .replace("@NAME@", &name)
                        .replace("@NUMBER@", &number.to_string())
                        .as_bytes(),
                )
                .unwrap();
                assert_eq!(
                    result.schema.tables()[position],
                    expected,
                    "{profile:?}/{mixed}: {kind}"
                );
                assert!(
                    result
                        .created_tables
                        .iter()
                        .any(|table| table.name == format!("_{name}"))
                );
                assert!(
                    result
                        .initial_rows
                        .iter()
                        .all(|group| group.table() != format!("_{name}"))
                );
                positions.push(position);
                numbers.push(number);
            }
            assert_eq!(
                positions,
                [positions[0], positions[0] + 1, positions[0] + 2]
            );
            assert_eq!(numbers, [numbers[0], numbers[0] + 1, numbers[0] + 2]);
            assert_eq!(
                result.created_tables.len(),
                control.created_tables.len() + 3
            );
            if mixed {
                assert!(
                    result
                        .schema
                        .view(positions[0] - 1)
                        .unwrap()
                        .name()
                        .starts_with("DocumentJournal")
                );
                assert!(
                    result
                        .schema
                        .view(positions[2] + 1)
                        .unwrap()
                        .name()
                        .starts_with("EcsBotInQueue")
                );
            }
            let service = |p: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| -> BTreeMap<String,Vec<u8>> {
                p.params.iter().filter(|r| r.name.ends_with(".si")).map(|r| (r.name.clone(), inflate(&r.bytes).unwrap())).collect()
            };
            let actual = service(&result);
            let reference = service(&control);
            let changes = actual
                .keys()
                .filter(|name| actual[*name] != reference[*name])
                .map(String::as_str)
                .collect::<Vec<_>>();
            assert_eq!(changes, [rows::REGISTRY, rows::TYPE_INDEX]);
            let index = TypeIndex::parse(&actual[rows::TYPE_INDEX]).unwrap();
            let section = index
                .sections
                .iter()
                .find(|s| kind_of_class(&s.class) == Some("IntegrationService"))
                .unwrap();
            let [entry] = section.entries.as_slice() else {
                panic!("one manager entry")
            };
            assert_eq!(&entry.object, id);
            let [slot] = entry.types.as_slice() else {
                panic!("one manager slot")
            };
            assert_eq!(slot.index, 0);
            assert_eq!(slot.type_id, names.types[0].type_id);
            assert_eq!(slot.value_id, names.types[0].value_id);
        }
    }
    assert!(
        refused.is_empty(),
        "measured empty IntegrationService refused: {refused:?}"
    );
}

#[test]
fn integration_service_rejects_aliased_manager_and_undeclared_asset() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let original = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                generated_type_standalone: Some("IntegrationService"),
                ..Default::default()
            },
        );
        plan(&original, &options).unwrap();
        let owners = descriptor_names(&original, "IntegrationService");
        let id = &owners[0];
        let descriptor = parse_row_strict(&inflate(&original.staged_rows[id]).unwrap()).unwrap();
        let names = object_names("IntegrationService", &descriptor).unwrap();
        for replacement in [
            id.as_str(),
            names.types[0].type_id.as_str(),
            ibcmd_restructure::service_cache::ALL_REFERENCE_TYPE_SET,
        ] {
            let mut invalid = original.clone();
            let plain = String::from_utf8(inflate(&invalid.staged_rows[id]).unwrap())
                .unwrap()
                .replace(&names.types[0].value_id, replacement);
            invalid
                .staged_rows
                .insert(id.clone(), deflate(plain.as_bytes()).unwrap());
            regenerate_versions(&mut invalid);
            let error = plan(&invalid, &options).unwrap_err();
            assert!(
                format!("{error:#}").contains("identity"),
                "{profile:?}: {error:#}"
            );
        }
        let mut invalid = original.clone();
        invalid.staged_rows.insert(
            format!("{id}.999"),
            deflate(b"unrepresented asset").unwrap(),
        );
        regenerate_versions(&mut invalid);
        assert!(plan(&invalid, &options).is_err());
    }
}

#[test]
fn integration_service_multi_owner_triplets_match_native_allocation_and_manager_index() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let stage = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                generated_type_standalone: Some("IntegrationServiceMultiple"),
                ..Default::default()
            },
        );
        let result = plan(&stage, &options).unwrap();
        let ids = descriptor_names(&stage, "IntegrationService");
        assert_eq!(ids.len(), 3);
        let types = TypeIndex::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|r| r.name == rows::TYPE_INDEX)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        let section = types
            .sections
            .iter()
            .find(|s| kind_of_class(&s.class) == Some("IntegrationService"))
            .unwrap();
        let order = ibcmd_restructure_engine::restructure::caches::order::iteration_order(
            ids.iter().map(String::as_str),
        )
        .unwrap();
        assert_eq!(
            section
                .entries
                .iter()
                .map(|e| e.object.as_str())
                .collect::<Vec<_>>(),
            order
        );
        let mut positions = Vec::new();
        let mut numbers = Vec::new();
        for id in &ids {
            let descriptor = parse_row_strict(&inflate(&stage.staged_rows[id]).unwrap()).unwrap();
            let names = object_names("IntegrationService", &descriptor).unwrap();
            let slots = &section
                .entries
                .iter()
                .find(|e| e.object == *id)
                .unwrap()
                .types;
            let [slot] = slots.as_slice() else {
                panic!("one measured manager type")
            };
            assert_eq!(
                (slot.index, &slot.type_id, &slot.value_id),
                (0, &names.types[0].type_id, &names.types[0].value_id)
            );
            for kind in [
                "IntegServiceSettings",
                "IntegServiceMsgBody",
                "IntegServiceExtMsgBody",
            ] {
                let number = result.names.number_of(id, kind).unwrap();
                numbers.push(number);
                positions.push(result.schema.position(&format!("{kind}{number}")).unwrap());
                assert!(
                    result
                        .initial_rows
                        .iter()
                        .all(|r| r.table() != format!("_{kind}{number}"))
                );
            }
        }
        assert!(numbers.windows(2).all(|w| w[1] == w[0] + 1));
        assert!(positions.windows(2).all(|w| w[1] == w[0] + 1));
    }
}

#[test]
fn external_data_source_roots_generate_three_slots_and_empty_parameter_relation() {
    use ibcmd_restructure::{
        brace::NIL_UUID,
        schema::{FieldEntry, TypeEntry},
    };
    use ibcmd_restructure_engine::restructure::caches::order::iteration_order;
    let mut errors = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (family, count) in [
            ("ExternalDataSource", 1),
            ("ExternalDataSourceMultiple", 12),
        ] {
            for mixed in [false, true] {
                let options = BootstrapOptions {
                    profile,
                    ..options()
                };
                let control = member_source_input(
                    profile,
                    false,
                    mixed.then_some(1),
                    mixed,
                    MemberSource::default(),
                );
                let control = plan(&control, &options).unwrap();
                let input = member_source_input(
                    profile,
                    false,
                    mixed.then_some(1),
                    mixed,
                    MemberSource {
                        generated_type_standalone: Some(family),
                        ..Default::default()
                    },
                );
                let result = match plan(&input, &options) {
                    Ok(plan) => plan,
                    Err(error) => {
                        errors.push(format!("{profile:?}/{family}/{mixed}: {error:#}"));
                        continue;
                    }
                };
                let parameter_number = result
                    .names
                    .number_of(NIL_UUID, "ExtDataSrcPrms")
                    .expect("global external parameter relation allocation");
                let relation = result.schema.named("ExtDataSrcPrms").unwrap();
                assert_eq!(relation.number().unwrap(), parameter_number);
                assert_eq!(
                    relation.fields().unwrap(),
                    [
                        FieldEntry::new("UserId", false, vec![TypeEntry::new("B", 16, 0, "", 0)]),
                        FieldEntry::new(
                            "ExtDataSrcId",
                            false,
                            vec![TypeEntry::new("B", 16, 0, "", 0)]
                        ),
                        FieldEntry::new(
                            "ConnectPrms",
                            true,
                            vec![TypeEntry::new("B", 2147483648, 0, "", 0)]
                        ),
                    ]
                );
                let indexes = relation.indexes().unwrap();
                assert_eq!(indexes.len(), 1);
                assert_eq!(indexes[0].name, "ByUsrExtDataSrc");
                assert!(indexes[0].unique && indexes[0].clustered);
                assert_eq!(indexes[0].fields, ["UserId", "ExtDataSrcId"]);
                let mut schema_without_parameters = result.schema.clone();
                schema_without_parameters.remove("ExtDataSrcPrms").unwrap();
                assert_eq!(
                    schema_without_parameters.to_text(),
                    control.schema.to_text()
                );
                let others = result
                    .created_tables
                    .iter()
                    .filter(|table| table.name != "_ExtDataSrcPrms")
                    .collect::<Vec<_>>();
                assert_eq!(others, control.created_tables.iter().collect::<Vec<_>>());
                assert_eq!(
                    result.created_tables.len(),
                    control.created_tables.len() + 1
                );
                assert_eq!(result.initial_rows, control.initial_rows);
                assert_eq!(
                    result.names.max,
                    control.names.max + if mixed { 1 } else { 2 }
                );
                assert_eq!(
                    result.names.number_of(NIL_UUID, "Consts"),
                    Some(result.names.max)
                );
                let params=|plan:&ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan|->BTreeMap<String,Vec<u8>>{plan.params.iter().filter(|row|row.name.ends_with(".si")).map(|row|(row.name.clone(),inflate(&row.bytes).unwrap())).collect()};
                let control_rows = params(&control);
                let result_rows = params(&result);
                let changed = control_rows
                    .keys()
                    .filter(|name| control_rows[*name] != result_rows[*name])
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                assert_eq!(changed, [rows::REGISTRY, rows::TYPE_INDEX]);
                let ids = descriptor_names(&input, "ExternalDataSource");
                assert_eq!(ids.len(), count);
                let index = TypeIndex::parse(&result_rows[rows::TYPE_INDEX]).unwrap();
                let registry =
                    ibcmd_restructure_engine::si::parse(&result_rows[rows::REGISTRY]).unwrap();
                let root_id = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
                    &input.staged_rows["root"],
                )
                .unwrap();
                let root =
                    parse_row_strict(&inflate(&input.staged_rows[&root_id]).unwrap()).unwrap();
                let collection = collections(&root)
                    .into_iter()
                    .find(|c| kind_of_class(&c.class) == Some("ExternalDataSource"))
                    .unwrap();
                let class = collection.class.as_str();
                let section = index.section(class).unwrap();
                assert_eq!(section.entries.len(), count);
                let root_ids = collection.objects;
                assert_eq!(
                    section
                        .entries
                        .iter()
                        .map(|entry| entry.object.as_str())
                        .collect::<Vec<_>>(),
                    iteration_order(root_ids.iter().map(String::as_str)).unwrap()
                );
                for id in ids {
                    let tree =
                        parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
                    let names = object_names("ExternalDataSource", &tree).unwrap();
                    let entry = section
                        .entries
                        .iter()
                        .find(|entry| entry.object == id)
                        .unwrap();
                    assert_eq!(entry.types.len(), 3);
                    for (ordinal, (actual, expected)) in
                        entry.types.iter().zip(&names.types).enumerate()
                    {
                        assert_eq!(actual.index, ordinal as u32);
                        assert_eq!(actual.type_id, expected.type_id);
                        assert_eq!(actual.value_id, expected.value_id);
                    }
                    let record = registry
                        .records
                        .iter()
                        .find(|record| record.uuid == id)
                        .unwrap();
                    assert_eq!(registry.classes[record.kind], class);
                }
            }
        }
    }
    assert!(errors.is_empty(), "ExternalDataSource refusal: {errors:?}");
}

#[test]
fn initial_external_data_sources_publish_the_native_service_inventory() {
    use ibcmd_restructure::configuration_service::parse_versions_plain;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for (family, count, prefix) in [
            (None, 0, vec![]),
            (Some("ExternalDataSource"), 1, vec![0x42]),
            (Some("ExternalDataSourceMultiple"), 12, vec![0x4b, 12]),
        ] {
            let input = member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    generated_type_standalone: family,
                    ..Default::default()
                },
            );
            let result = plan(&input, &options).unwrap();
            let mut ids = family
                .map(|_| descriptor_names(&input, "ExternalDataSource"))
                .unwrap_or_default();
            ids.sort();
            assert_eq!(ids.len(), count);
            let sources: BTreeMap<_, _> = result
                .files
                .iter()
                .filter(|row| row.name.starts_with("EDB_"))
                .map(|row| (row.name.as_str(), row.bytes.as_slice()))
                .collect();
            assert_eq!(sources.len(), count, "{profile:?}/{family:?}");
            let vector = result
                .files
                .iter()
                .find(|row| row.name == "{B938CB6A-A220-433D-9459-39751741348C}");
            if count == 0 {
                assert!(vector.is_none());
                continue;
            }
            let mut expected = prefix;
            for id in ids {
                let name = format!("EDB_{id}_00000000-0000-0000-0000-000000000000");
                assert_eq!(
                    inflate(sources[name.as_str()]).unwrap(),
                    "\u{feff}{1,\r\n{0,\r\n{0}\r\n}\r\n}".as_bytes()
                );
                assert_eq!(
                    sources[name.as_str()],
                    &[
                        0x7b, 0xbf, 0x7b, 0x7f, 0xb5, 0xa1, 0x0e, 0x2f, 0x57, 0xb5, 0x01, 0x98,
                        0xa8, 0xe5, 0xe5, 0x02, 0x21, 0x00
                    ]
                );
                expected.push(0x95);
                expected.extend(Uuid::parse_str(&id).unwrap().to_bytes_le());
            }
            let versions =
                parse_versions_plain(&inflate(&input.staged_rows["versions"]).unwrap()).unwrap();
            expected.extend([0x81, 0x95]);
            expected.extend(Uuid::parse_str(&versions.generation).unwrap().to_bytes_le());
            expected.push(0x20);
            assert_eq!(vector.unwrap().bytes, expected, "{profile:?}/{family:?}");
        }
    }
}

#[test]
fn external_source_registry_cannot_be_overwritten_on_an_empty_active_configuration() {
    let options = options();
    let mut input = member_source_input(
        options.profile,
        false,
        None,
        false,
        MemberSource {
            generated_type_standalone: Some("ExternalDataSource"),
            ..Default::default()
        },
    );
    input
        .files
        .insert("{b938cb6a-a220-433d-9459-39751741348c}".into(), vec![0]);
    let error = plan(&input, &options).unwrap_err();
    assert!(format!("{error:#}").contains("existing external source registry"));
}

#[test]
fn external_data_source_rejects_nonempty_or_auxiliary_metadata_and_late_slot_aliases() {
    use ibcmd_restructure::{
        brace::{Brace, serialize_row},
        schema::external_data_source_layout,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let original = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                generated_type_standalone: Some("ExternalDataSourceMultiple"),
                ..Default::default()
            },
        );
        plan(&original, &options).unwrap();
        let owners = descriptor_names(&original, "ExternalDataSource");
        let read = |owner: &str| {
            parse_row_strict(&inflate(&original.staged_rows[owner]).unwrap()).unwrap()
        };
        let first = object_names("ExternalDataSource", &read(&owners[0])).unwrap();
        let other = object_names("ExternalDataSource", &read(&owners[1])).unwrap();
        for replacement in [
            first.types[0].value_id.as_str(),
            other.types[1].value_id.as_str(),
            owners[1].as_str(),
            ibcmd_restructure::service_cache::ALL_REFERENCE_TYPE_SET,
        ] {
            let mut input = original.clone();
            let plain = String::from_utf8(inflate(&input.staged_rows[&owners[0]]).unwrap())
                .unwrap()
                .replace(&first.types[2].value_id, replacement);
            input
                .staged_rows
                .insert(owners[0].clone(), deflate(plain.as_bytes()).unwrap());
            regenerate_versions(&mut input);
            let before = input.staged_rows.clone();
            let err = plan(&input, &options).unwrap_err();
            assert!(
                format!("{err:#}").contains("identity"),
                "{profile:?} incorrect alias refusal: {err:#}"
            );
            assert_eq!(input.staged_rows, before);
        }
        let mut input = original.clone();
        let mut tree = read(&owners[0]);
        let Brace::List(items) = &mut tree else {
            panic!("expected root external descriptor")
        };
        let collection = items
            .iter_mut()
            .find_map(|node| match node {
                Brace::List(fields)
                    if fields.first().and_then(Brace::as_atom)
                        == Some(external_data_source_layout::EMPTY_COLLECTIONS[0]) =>
                {
                    Some(fields)
                }
                _ => None,
            })
            .unwrap();
        collection[1] = Brace::num(1);
        collection.push(Brace::atom(Uuid::from_u128(0x817ed5).to_string()));
        input
            .staged_rows
            .insert(owners[0].clone(), deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(&mut input);
        let err = plan(&input, &options).unwrap_err();
        assert!(
            format!("{err:#}").contains("lists missing Cube descriptor"),
            "{profile:?}: {err:#}"
        );
        let mut input = original.clone();
        input.staged_rows.insert(
            format!("{}.999", owners[0]),
            deflate(b"unrepresented asset").unwrap(),
        );
        regenerate_versions(&mut input);
        let err = plan(&input, &options).unwrap_err();
        assert!(
            format!("{err:#}").contains("unmeasured auxiliary asset"),
            "{profile:?}: {err:#}"
        );
    }
}

#[test]
fn generated_only_roots_reserve_constants_name_exactly_as_the_platform() {
    use ibcmd_restructure::brace::NIL_UUID;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let control = member_source_input(profile, false, None, false, MemberSource::default());
        let control = plan(&control, &options).unwrap();
        for (family, constants) in [
            ("DefinedType", true),
            ("SettingsStorage", true),
            ("WSReference", false),
            ("all", true),
        ] {
            let input = member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    generated_type_standalone: Some(family),
                    ..Default::default()
                },
            );
            let candidate = plan(&input, &options).unwrap();
            assert_eq!(candidate.schema.to_text(), control.schema.to_text());
            assert!(candidate.created_tables.is_empty() && candidate.initial_rows.is_empty());
            assert_eq!(
                candidate.names.max,
                control.names.max + u64::from(constants),
                "{profile:?}: {family}"
            );
            assert_eq!(
                candidate.names.number_of(NIL_UUID, "Consts"),
                constants.then_some(control.names.max + 1)
            );
            // The executor publishes service rows, not the planner's private
            // names field. A descriptor-only allocation must enter that same
            // publication even though there are no new physical tables.
            let published = candidate
                .params
                .iter()
                .find(|row| row.name == ibcmd_restructure::service_cache::DB_NAMES);
            assert_eq!(
                published.is_some(),
                constants,
                "{profile:?}: {family} names publication"
            );
            assert_eq!(
                candidate
                    .params
                    .iter()
                    .any(|row| { row.name == ibcmd_restructure::service_cache::DB_NAMES_VERSION }),
                constants,
                "{profile:?}: {family} names version publication"
            );
            if let Some(row) = published {
                assert_eq!(
                    inflate(&row.bytes).unwrap(),
                    inflate(&candidate.names.to_row().unwrap()).unwrap()
                );
            }
            if family == "all" {
                let row = candidate
                    .params
                    .iter()
                    .find(|row| row.name == rows::TYPE_INDEX)
                    .unwrap();
                let index = TypeIndex::parse(&inflate(&row.bytes).unwrap()).unwrap();
                let families = index
                    .sections
                    .iter()
                    .map(|section| kind_of_class(&section.class).unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(
                    families,
                    ["WSReference", "SettingsStorage", "DefinedType"],
                    "{profile:?}: standalone type index order"
                );
            }
        }
    }
}

#[test]
fn measured_generated_type_roots_publish_exact_declared_patterns_and_manager_slots() {
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let aux = cohort(profile, false);
        let input = cohort(profile, true);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let control = plan(&aux, &options).unwrap();
        let mixed = match plan(&input, &options) {
            Ok(plan) => plan,
            Err(error) => {
                refused.push(format!("{profile:?}: {error:#}"));
                continue;
            }
        };
        assert_eq!(control.schema.to_text(), mixed.schema.to_text());
        assert_eq!(control.names.to_text(), mixed.names.to_text());
        assert_eq!(control.created_tables, mixed.created_tables);
        assert_eq!(control.initial_rows, mixed.initial_rows);
        let payloads = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| -> BTreeMap<String,Vec<u8>> {
            plan.params.iter().filter(|row| row.name.ends_with(".si")).map(|row| (row.name.clone(), inflate(&row.bytes).unwrap())).collect()
        };
        let control_rows = payloads(&control);
        let mixed_rows = payloads(&mixed);
        let mut changed = control_rows
            .keys()
            .filter(|name| control_rows[*name] != mixed_rows[*name])
            .map(String::as_str)
            .collect::<Vec<_>>();
        changed.sort_unstable();
        assert_eq!(changed, [rows::REGISTRY, rows::TYPE_INDEX, rows::TYPE_SETS]);
        let root_id = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
            &input.staged_rows["root"],
        )
        .unwrap();
        let root = parse_row_strict(&inflate(&input.staged_rows[&root_id]).unwrap()).unwrap();
        let root = collections(&root);
        let index = TypeIndex::parse(&mixed_rows[rows::TYPE_INDEX]).unwrap();
        let control_sets = TypeSets::parse(&control_rows[rows::TYPE_SETS]).unwrap();
        let sets = TypeSets::parse(&mixed_rows[rows::TYPE_SETS]).unwrap();
        let mut patterns = Vec::new();
        for (_, kind) in FAMILIES {
            let collection = root
                .iter()
                .find(|collection| kind_of_class(&collection.class) == Some(*kind))
                .unwrap();
            let objects = &collection.objects;
            let section = index.section(&collection.class).unwrap();
            assert_eq!(section.entries.len(), objects.len());
            assert!(!objects.is_empty());
            for object in objects {
                let tree = parse_row_strict(&inflate(&input.staged_rows[object]).unwrap()).unwrap();
                let names = object_names(kind, &tree).unwrap();
                let [generated] = names.types.as_slice() else {
                    panic!("measured singleton generated type")
                };
                let [slot] = section
                    .entries
                    .iter()
                    .find(|entry| entry.object == *object)
                    .unwrap()
                    .types
                    .as_slice()
                else {
                    panic!("measured singleton type slot")
                };
                assert_eq!(slot.type_id, generated.type_id);
                assert_eq!(slot.value_id, generated.value_id);
                assert_eq!(slot.index, 0);
                if let Some(pattern) = names.type_definition {
                    patterns.push((
                        generated.type_id.clone(),
                        pattern.as_list().unwrap()[1..].to_vec(),
                    ));
                }
            }
        }
        assert_eq!(patterns.len(), 4);
        let at = control_sets.sets.len() - 4; // measured global-seed position
        let mut expected = control_sets.sets;
        expected.splice(at..at, patterns);
        assert_eq!(sets.sets, expected);
    }
    assert!(
        refused.is_empty(),
        "measured generated-type roots refused: {refused:?}"
    );
}

#[test]
fn generated_type_owners_refuse_unrepresented_rows_and_aliased_identities() {
    use ibcmd_restructure::brace::{Brace, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = cohort(profile, true);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        plan(&original, &options).unwrap();
        let defined = descriptor_names(&original, "DefinedType");
        let ws = descriptor_names(&original, "WSReference");
        let settings = descriptor_names(&original, "SettingsStorage");
        let read = |owner: &str| {
            parse_row_strict(&inflate(&original.staged_rows[owner]).unwrap()).unwrap()
        };
        let first = object_names("DefinedType", &read(&defined[0])).unwrap();
        let other = object_names("SettingsStorage", &read(&settings[0])).unwrap();
        let id = &first.types[0].type_id;
        for replacement in [
            &first.types[0].value_id,
            &other.types[0].type_id,
            &ws[0],
            &ibcmd_restructure::service_cache::ALL_REFERENCE_TYPE_SET.to_owned(),
        ] {
            let mut input = original.clone();
            let plain = String::from_utf8(inflate(&input.staged_rows[&defined[0]]).unwrap())
                .unwrap()
                .replace(id, replacement);
            input
                .staged_rows
                .insert(defined[0].clone(), deflate(plain.as_bytes()).unwrap());
            let before = input.staged_rows.clone();
            assert!(
                plan(&input, &options).is_err(),
                "{profile:?}: aliased generated identity admitted"
            );
            assert_eq!(input.staged_rows, before);
        }
        let mut input = original.clone();
        let mut tree = read(&ws[0]);
        let Brace::List(items) = &mut tree else {
            panic!("expected descriptor tuple")
        };
        items.push(Brace::num(123));
        input
            .staged_rows
            .insert(ws[0].clone(), deflate(&serialize_row(&tree)).unwrap());
        assert!(
            plan(&input, &options).is_err(),
            "{profile:?}: unrepresented descriptor field admitted"
        );
        let mut input = original.clone();
        let harmless_module = ibcmd_module_blob::pack_module_blob_bytes_base_free(
            b"Procedure Probe()\nEndProcedure\n",
            None,
        )
        .unwrap()
        .blob;
        input
            .staged_rows
            .insert(format!("{}.0", settings[0]), harmless_module);
        regenerate_versions(&mut input);
        let error = plan(&input, &options).unwrap_err();
        assert!(format!("{error:#}").contains("unmeasured auxiliary asset"));
    }
}

#[test]
fn every_generated_slot_respects_the_native_global_type_set_namespace() {
    let reserved = ibcmd_restructure::service_cache::ALL_REFERENCE_TYPE_SET;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = cohort(profile, true);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        plan(&original, &options).unwrap();
        for kind in ["DefinedType", "SettingsStorage", "WSReference"] {
            let owner = descriptor_names(&original, kind).remove(0);
            let plain = inflate(&original.staged_rows[&owner]).unwrap();
            let names = object_names(kind, &parse_row_strict(&plain).unwrap()).unwrap();
            let generated = &names.types[0];
            for identity in [&generated.type_id, &generated.value_id] {
                let mut modified = original.clone();
                let text = String::from_utf8(plain.clone())
                    .unwrap()
                    .replace(identity, reserved);
                modified
                    .staged_rows
                    .insert(owner.clone(), deflate(text.as_bytes()).unwrap());
                assert!(
                    plan(&modified, &options).is_err(),
                    "{profile:?}: {kind} global type set collision admitted"
                );
            }
        }
    }
}
