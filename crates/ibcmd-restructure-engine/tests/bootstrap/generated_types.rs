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
const EDS_FORM_PROBES: &[(&str, &str, &str, &str)] = &[
    (
        "table",
        "ProbeTableForm",
        "e16a0000-0000-4000-8000-000000000011",
        "87f7ae12-3120-4257-92a1-11beacd7b790",
    ),
    (
        "cube",
        "ProbeCubeForm",
        "e16a0000-0000-4000-8000-000000000012",
        "959bb0a7-39af-49f7-97cd-b9702bcf6cf0",
    ),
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
    if matches!(
        family,
        "ExternalDataSourceNested"
            | "ExternalDataSourceNestedExtraField"
            | "ExternalDataSourceNestedForms"
            | "ExternalDataSourceNestedFormsExtraField"
    ) {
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
            let mut xml = std::fs::read_to_string(matrix.join(format!("{name}.xml")))
                .unwrap()
                .replace("version=\"2.20\"", &format!("version=\"{version}\""));
            if name == "table"
                && matches!(
                    family,
                    "ExternalDataSourceNestedExtraField"
                        | "ExternalDataSourceNestedFormsExtraField"
                )
            {
                let start = xml.find("<Field uuid=").unwrap();
                let end = xml.find("</Field>").unwrap() + "</Field>".len();
                let extra = xml[start..end]
                    .replace(
                        "63ec6041-a6b3-40b5-88d9-ba4a95747bbb",
                        "deed0000-0000-4000-8000-000000000001",
                    )
                    .replace("Поле1", "ДополнительноеПоле")
                    .replace("<NameInDataSource>Test<", "<NameInDataSource>ExtraSource<");
                xml.insert_str(end, &extra);
            }
            if matches!(
                family,
                "ExternalDataSourceNestedForms" | "ExternalDataSourceNestedFormsExtraField"
            ) {
                for (_, form_name, form_id, _) in
                    EDS_FORM_PROBES.iter().filter(|probe| probe.0 == name)
                {
                    let donor = std::fs::read_to_string(public.join(
                        "Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml",
                    ))
                    .unwrap();
                    let donor_id = MetadataXml::parse(donor.as_bytes())
                        .unwrap()
                        .object()
                        .unwrap()
                        .attr("uuid")
                        .unwrap()
                        .to_owned();
                    let form_xml = donor
                        .replace(&donor_id, form_id)
                        .replace("CovOwnedScalarButtonCheck_true", form_name);
                    xml = xml.replace(
                        "</ChildObjects>",
                        &format!("<Form>{form_name}</Form></ChildObjects>"),
                    );
                    files.push((
                        source.join(
                            PathBuf::from(&path)
                                .with_extension("")
                                .join("Forms")
                                .join(format!("{form_name}.xml")),
                        ),
                        Arc::new(form_xml.into_bytes()),
                    ));
                }
            }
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
fn initial_multiple_nested_eds_owners_match_native_virtual_names_and_xdto_order() {
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_restructure::schema::external_data_source_layout as eds;
    use sha2::{Digest, Sha256};

    // Independently read from both native applied compact 12-root generated
    // fixtures. These are hashes of complete inflated native payloads, not
    // expectations regenerated from the candidate or one selected owner.
    let expected = [
        (
            "173b7ced-d145-587e-a3a6-766d81d49a1d",
            "b12e2585c39dcd769123aa1de1b8ebfc88c5d08085f41a255c9ab0fb5b9eaebd",
        ),
        (
            "2043c013-d295-54bd-8785-8f03702d6303",
            "9b57aca2ad68950ce098e63ce8bb9286c69eb717a60bff06aaea2c98adfc5384",
        ),
        (
            "390f35ed-1c5d-5dc6-bb49-f7740c2e14ca",
            "d3870d2bbb404e64d44947a2901453eefed08752d7e1802a4db9261060f13384",
        ),
        (
            "4532ee07-c38f-5b9e-b764-4b3a4e91b0b3",
            "e9e1de84a67b9d2ccaad2ce1b4760d99c2e6a3f2ce353b2b51e711a68edd3be8",
        ),
        (
            "499a2129-4d7a-51d5-81cf-b3f35b2384f6",
            "a8578f9b32d6d4d4b21867cf4f48edfc0584520a9b8a8804b54998e32df135bb",
        ),
        (
            "4bc2ce05-90ae-575b-9caf-69915ad44919",
            "74ca2c4b6def78fa88d32c2819d112fd904c7cbde03b0f07b5b6e9be261649b2",
        ),
        (
            "4daf4319-4a25-5af8-b627-05d1bb5490e2",
            "5e3659de54c08fb7c29d9636552d4d514e647d12f686ea1932163074b668b109",
        ),
        (
            "62940837-c6a6-5c4a-b459-895b20498111",
            "65167c470bbfede3b8afe5541c38a1f683e9f98a09a9884486399352e4c760eb",
        ),
        (
            "9640d356-13fd-57fe-a570-8eb0a150ab3e",
            "ffb94b0153ad2c63ebd8c0a05ac6c948211337d13fac7059ab9424a25755fd8a",
        ),
        (
            "9a212fac-66b2-5cc7-adb9-7342021abb9f",
            "053d9f9df5e0f687ea3b064dc20491b5541aba8204c688d6d70bf75772c326b8",
        ),
        (
            "a50913ca-5295-58c2-ab20-ce21a1123123",
            "5335e4a2f06e7b6533badac14c11249a3a7b0260ef2cac9fe7905c53f0d38547",
        ),
        (
            "aec490cd-e283-58f4-817b-202c949beef1",
            "446522e804d33470b01e65cbe1c714917e5d223def3aca740c8bddfb5f7da03d",
        ),
    ];
    // Native empty File infobases on both measured profiles already have
    // these 52 service names. Preserve their actual prefix so the assertion
    // covers the complete DBNames payload, not just the appended EDS range.
    let core = ibcmd_restructure::names::DbNames {
        max: 52,
        entries: [
            "DbSegments",
            "DbSegmentsItems",
            "WebSocketClients",
            "ExtensionsRestruct",
            "ExtensionsRestructNGS",
            "ExtensionsInfo",
            "ExtensionsInfoNGS",
            "SystemSettings",
            "CommonSettings",
            "RepSettings",
            "RepVarSettings",
            "FrmDtSettings",
            "DynListSettings",
            "ErrorProcessingSettings",
            "URLExternalData",
            "InternalSettings",
            "DefaultSystemSettings",
            "DefaultInternalSettings",
            "DbCopiesInfoBaseUse",
            "DbCopiesUpdateTableStat",
            "DbCopiesUpdateStat",
            "DbCopies",
            "DbCopiesSettings",
            "DbCopiesTrLogs",
            "DbCopiesTrTables",
            "DbCopiesUpdates",
            "DbCopiesTablesStates",
            "DbCopiesInitialLast",
            "DbCopiesTrChanges",
            "DbCopiesTrChObj",
            "MobileClientDataExchange",
            "Bots",
            "DataHistoryQueue0",
            "DataHistoryVersions",
            "DataHistoryLatestVersions",
            "DataHistoryMetadata",
            "DataHistorySettings",
            "DataHistoryAfterWriteQueue",
            "RefOpt",
            "ChrcOpt",
            "AccOpt",
            "CKindsOpt",
            "UsersWorkHistory",
            "ODataSettings",
            "STTSettings",
            "STTGrammar",
            "STTGrammarChecksum",
            "STTModels",
            "STTModelsDesc",
            "Descr",
            "Acoustic",
            "LangModel",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, kind)| ibcmd_restructure::names::NameEntry {
            uuid: Uuid::nil().to_string(),
            kind: kind.to_owned(),
            number: index as u64 + 1,
        })
        .collect(),
    };
    let digest = |packed: &[u8]| format!("{:x}", Sha256::digest(inflate(packed).unwrap()));
    for (profile, build) in [
        (BootstrapProfile::Platform83, "8.3.27.2214"),
        (BootstrapProfile::Platform85, "8.5.1.1529"),
    ] {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(build)
            .join("corpus-nested-external-data-source/configuration.cf.b64");
        let cf =
            ibcmd_1c_text::decode_base64_mime_lenient(&std::fs::read_to_string(fixture).unwrap())
                .unwrap();
        let archive = decode_packed_archive(
            std::io::Cursor::new(&cf),
            ResourceLimits::for_input_bytes(cf.len() as u64),
            StorageProfileId::parse("storage:test").unwrap(),
        )
        .unwrap();
        let mut staged_rows = archive
            .entries()
            .iter()
            .map(|entry| (entry.name().to_owned(), entry.payload().to_vec()))
            .collect::<BTreeMap<_, _>>();
        // Use the independently stored descriptor rows; a real first load
        // allocates a fresh configuration generation over that inventory.
        staged_rows.remove("versions");
        let names = staged_rows.keys().cloned().collect::<Vec<_>>();
        staged_rows.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        );
        let input = BootstrapInput {
            active_rows: BTreeMap::new(),
            staged_rows,
            params: BTreeMap::from([("DBNames".into(), core.to_row().unwrap())]),
            files: BTreeMap::new(),
            schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
        };
        let actual = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let mut mismatches = Vec::new();
        for (name, hash) in [
            (
                "DBNames",
                "db13e13af41d3dccb7ff6c2a0de26c79aed9eac21a481b4d66b3909fca6e1851",
            ),
            (
                rows::NAMES_TABLES,
                "e94f5691cdfcc00597b762764426921da090ab56840dcc81eb1ac91407e1e892",
            ),
            (
                rows::XDTO,
                "4d626865d815326c34f28776f8cd4ade31a65775b06d18e342e490960b10fdfc",
            ),
        ] {
            let row = actual
                .params
                .iter()
                .find(|r| r.name.eq_ignore_ascii_case(name))
                .unwrap();
            if digest(&row.bytes) != hash {
                mismatches.push(name.to_owned());
            }
        }
        let owners = actual
            .files
            .iter()
            .filter(|row| row.name.starts_with(eds::FILE_OWNER_PREFIX))
            .collect::<Vec<_>>();
        assert_eq!(owners.len(), expected.len());
        for (owner, hash) in expected {
            let key = format!("{}{owner}_{}", eds::FILE_OWNER_PREFIX, Uuid::nil());
            let row = owners.iter().find(|r| r.name == key).unwrap();
            if digest(&row.bytes) != hash {
                mismatches.push(key);
            }
        }
        assert!(mismatches.is_empty(), "{profile:?}: {mismatches:?}");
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
fn initial_nested_eds_owned_managed_forms_are_bound_without_physical_allocation() {
    use ibcmd_restructure::schema::external_data_source_child_layout as eds;
    use ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan;
    use ibcmd_restructure_engine::si;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = |family| {
            member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    generated_type_standalone: Some(family),
                    ..Default::default()
                },
            )
        };
        let before = plan(&input("ExternalDataSourceNested"), &opts).unwrap();
        let stage = input("ExternalDataSourceNestedForms");
        let after = plan(&stage, &opts).unwrap();
        let cache = |result: &BootstrapPlan, name: &str| {
            inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == name)
                    .unwrap()
                    .bytes,
            )
            .unwrap()
        };
        for name in [
            rows::TYPE_INDEX,
            rows::NAMES_TABLES,
            rows::HELP_PROPS,
            rows::XDTO,
        ] {
            assert_eq!(
                cache(&before, name),
                cache(&after, name),
                "{profile:?}: unrelated cache {name}"
            );
        }
        assert_eq!(before.created_tables.len(), after.created_tables.len());
        assert_eq!(before.names.entries, after.names.entries);
        let old = si::parse(&cache(&before, rows::REGISTRY)).unwrap();
        let new = si::parse(&cache(&after, rows::REGISTRY)).unwrap();
        assert_eq!(new.records.len(), old.records.len() + EDS_FORM_PROBES.len());
        assert_eq!(
            new.records
                .iter()
                .filter(|record| !EDS_FORM_PROBES.iter().any(|probe| probe.2 == record.uuid))
                .map(|record| (
                    &record.uuid,
                    &record.parent,
                    &new.classes[record.kind],
                    &record.name
                ))
                .collect::<Vec<_>>(),
            old.records
                .iter()
                .map(|record| (
                    &record.uuid,
                    &record.parent,
                    &old.classes[record.kind],
                    &record.name
                ))
                .collect::<Vec<_>>(),
        );
        for (owner, name, id, parent) in EDS_FORM_PROBES {
            let record = &new.records[new.index_of(id).unwrap()];
            assert_eq!(record.parent, *parent);
            assert_eq!(record.name, *name);
            assert_eq!(
                new.classes[record.kind],
                if *owner == "table" {
                    eds::TABLE_FORMS_COLLECTION
                } else {
                    eds::CUBE_FORMS_COLLECTION
                }
            );
            assert!(after.asset_rows.contains(&format!("{id}.0")));
        }
        let mut missing = stage.clone();
        missing
            .staged_rows
            .remove(&format!("{}.0", EDS_FORM_PROBES[0].2))
            .unwrap();
        regenerate_versions(&mut missing);
        assert!(
            plan(&missing, &opts).is_err(),
            "missing declared EDS form body"
        );
        let mut wrong_class = stage.clone();
        let table = EDS_FORM_PROBES[0].3;
        let row = String::from_utf8(inflate(&wrong_class.staged_rows[table]).unwrap()).unwrap();
        assert_eq!(row.matches(eds::TABLE_FORMS_COLLECTION).count(), 1);
        wrong_class.staged_rows.insert(
            table.to_owned(),
            deflate(
                row.replace(eds::TABLE_FORMS_COLLECTION, eds::CUBE_FORMS_COLLECTION)
                    .as_bytes(),
            )
            .unwrap(),
        );
        regenerate_versions(&mut wrong_class);
        assert!(
            plan(&wrong_class, &opts).is_err(),
            "foreign EDS Form owner class"
        );
    }
}

#[test]
fn retained_nested_eds_form_membership_restores_the_complete_registry() {
    use ibcmd_restructure_engine::restructure::bootstrap::{
        BootstrapPlan, ExistingOwnedFormsInput, project_existing_owned_forms,
    };
    fn param<'a>(plan: &'a BootstrapPlan, name: &str) -> &'a [u8] {
        &plan
            .params
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .bytes
    }
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = |family| {
            member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    generated_type_standalone: Some(family),
                    ..Default::default()
                },
            )
        };
        let absent = input("ExternalDataSourceNested");
        let mut present = input("ExternalDataSourceNestedForms");
        // The native DimensionTable descriptor has generated hidden field
        // identities absent from XML. A retained stage must carry the
        // unchanged owner row, not synthesize those identities anew.
        let dimension = "79581bb0-b72d-43bb-b988-8f45c602139a";
        present
            .staged_rows
            .insert(dimension.to_owned(), absent.staged_rows[dimension].clone());
        regenerate_versions(&mut present);
        let original = plan(&absent, &opts).unwrap();
        let with_forms = plan(&present, &opts).unwrap();
        // The measured Form cohort must not silently absorb a Table Field
        // append just because the same parent descriptor also changes.
        let mut mixed = input("ExternalDataSourceNestedFormsExtraField");
        mixed
            .staged_rows
            .insert(dimension.to_owned(), absent.staged_rows[dimension].clone());
        regenerate_versions(&mut mixed);
        assert!(
            project_existing_owned_forms(&ExistingOwnedFormsInput {
                before: &absent.staged_rows,
                effective: &mixed.staged_rows,
                registry: param(&original, rows::REGISTRY),
                help_props: param(&original, rows::HELP_PROPS),
                synonyms: param(&original, rows::SYNONYMS),
                profile,
            })
            .is_err(),
            "{profile:?}: mixed EDS Field append needs its separate typed cache transition"
        );
        for (before, after, old_plan, expected_plan, adding) in [
            (&absent, &present, &original, &with_forms, true),
            (&present, &absent, &with_forms, &original, false),
        ] {
            let result = project_existing_owned_forms(&ExistingOwnedFormsInput {
                before: &before.staged_rows,
                effective: &after.staged_rows,
                registry: param(old_plan, rows::REGISTRY),
                help_props: param(old_plan, rows::HELP_PROPS),
                synonyms: param(old_plan, rows::SYNONYMS),
                profile,
            })
            .unwrap();
            assert_eq!(
                result.owner_descriptors,
                EDS_FORM_PROBES
                    .iter()
                    .map(|probe| probe.3.to_owned())
                    .collect(),
            );
            let changed: std::collections::BTreeSet<_> = EDS_FORM_PROBES
                .iter()
                .flat_map(|probe| [probe.2.to_owned(), format!("{}.0", probe.2)])
                .collect();
            if adding {
                assert_eq!(result.added_rows, changed);
                assert!(result.removed_rows.is_empty());
            } else {
                assert_eq!(result.removed_rows, changed);
                assert!(result.added_rows.is_empty());
            }
            assert_eq!(
                inflate(&result.registry.bytes).unwrap(),
                inflate(param(expected_plan, rows::REGISTRY)).unwrap(),
                "{profile:?}: initial and retained nested EDS registry agree",
            );
            for cache in result.caches {
                assert_eq!(
                    inflate(&cache.bytes).unwrap(),
                    inflate(param(expected_plan, &cache.name)).unwrap(),
                    "{profile:?}: complete nested EDS Form cache inverse {}",
                    cache.name,
                );
            }
        }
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
