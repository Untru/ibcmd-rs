use std::{path::PathBuf, sync::Arc};

use ibcmd_config_apply::{
    portable::plan_first,
    restructure::bootstrap::{BootstrapOptions, BootstrapProfile},
    snapshot::{ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp},
};
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure_engine::restructure::{names::deflate, storage};
use uuid::Uuid;

#[path = "../../../tests/support/accumulation_register_source.rs"]
mod accumulation_register_source;
#[path = "../../../tests/support/common_attribute_source.rs"]
mod common_attribute_source;
#[path = "../../../tests/support/defined_type_source.rs"]
mod defined_type_source;
#[path = "../../../tests/support/information_register_source.rs"]
mod information_register_source;
#[path = "../../../tests/common/initial_commands.rs"]
mod initial_commands;
#[path = "../../../tests/common/initial_subsystems.rs"]
mod initial_subsystems;
#[path = "../../../tests/common/owner_members.rs"]
mod owner_members;
#[path = "../../../tests/support/static_registry_source.rs"]
mod static_registry_source;

fn row(name: &str, bytes: Vec<u8>, clock: &StoredTimestamp) -> StoredRow {
    StoredRow {
        name: name.into(),
        part: 0,
        creation: clock.clone(),
        modified: clock.clone(),
        attributes: 9,
        data_size: bytes.len() as u64,
        bytes,
    }
}

fn first_stage(profile: BootstrapProfile, clock: &StoredTimestamp) -> ConfigurationSnapshot {
    staged_configuration(profile, clock, false)
}

fn staged_configuration(
    profile: BootstrapProfile,
    clock: &StoredTimestamp,
    physical: bool,
) -> ConfigurationSnapshot {
    staged_configuration_features(profile, clock, physical, false, false).0
}

fn staged_configuration_members(
    profile: BootstrapProfile,
    clock: &StoredTimestamp,
    physical: bool,
    members: bool,
) -> ConfigurationSnapshot {
    staged_configuration_features(profile, clock, physical, members, false).0
}

fn staged_configuration_with_registry(
    profile: BootstrapProfile,
    clock: &StoredTimestamp,
    physical: bool,
    static_registry: bool,
) -> (
    ConfigurationSnapshot,
    Vec<static_registry_source::StaticOwner>,
) {
    staged_configuration_features(profile, clock, physical, false, static_registry)
}

fn staged_configuration_features(
    profile: BootstrapProfile,
    clock: &StoredTimestamp,
    physical: bool,
    members: bool,
    static_registry: bool,
) -> (
    ConfigurationSnapshot,
    Vec<static_registry_source::StaticOwner>,
) {
    staged_configuration_cohort(profile, clock, physical, members, static_registry, None)
}

fn staged_configuration_cohort(
    profile: BootstrapProfile,
    clock: &StoredTimestamp,
    physical: bool,
    members: bool,
    static_registry: bool,
    defined: Option<defined_type_source::Case>,
) -> (
    ConfigurationSnapshot,
    Vec<static_registry_source::StaticOwner>,
) {
    staged_configuration_additions(
        profile,
        clock,
        physical,
        members,
        static_registry,
        defined,
        (None, None, false, None),
    )
}

fn staged_configuration_additions(
    profile: BootstrapProfile,
    clock: &StoredTimestamp,
    physical: bool,
    members: bool,
    static_registry: bool,
    defined: Option<defined_type_source::Case>,
    additions: (
        Option<information_register_source::Case>,
        Option<accumulation_register_source::Case>,
        bool,
        Option<common_attribute_source::Mode>,
    ),
) -> (
    ConfigurationSnapshot,
    Vec<static_registry_source::StaticOwner>,
) {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let (source, version) = match profile {
        BootstrapProfile::Platform83 => (fixtures.join("empty-xml-8.3.27"), "2.20"),
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
        BootstrapProfile::Platform85 => (fixtures.join("tiny-source"), "2.21"),
    };
    let mut config = std::fs::read(source.join("Configuration.xml")).unwrap();
    let (information_registers, accumulation_registers, commands, common_attributes) = additions;
    if physical {
        config = String::from_utf8(config)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<Catalog>CovTemplate</Catalog><Document>CovTemplate</Document></ChildObjects>",
            )
            .into_bytes();
    }
    let mut files = vec![(source.join("Configuration.xml"), Arc::new(config.clone()))];
    for collection in ["Languages", "CommonModules"] {
        let directory = source.join(collection);
        if directory.exists() {
            for item in std::fs::read_dir(directory).unwrap() {
                let path = item.unwrap().path();
                if path.extension().is_some_and(|ext| ext == "xml") {
                    let bytes = std::fs::read(&path).unwrap();
                    files.push((path, Arc::new(bytes)));
                }
            }
        }
    }
    if physical {
        let coverage = fixtures.join("../1c-fixtures/coverage");
        for (family, folder) in [("Catalogs", "catalogs"), ("Documents", "documents")] {
            let native = match profile {
                BootstrapProfile::Platform83 => coverage.join("8.3.27.2342").join(folder),
                BootstrapProfile::Platform854 => {
                    unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
                }
                BootstrapProfile::Platform85 => coverage.join("8.5.1.1529/combined"),
            };
            let relative = format!("{family}/CovTemplate.xml");
            let mut xml = std::fs::read(native.join("native").join(&relative)).unwrap();
            if members {
                let base = if family == "Catalogs" {
                    1000u128
                } else {
                    2000u128
                };
                let mut children = owner_members::attribute_xml(
                    &Uuid::from_u128(base + 1).to_string(),
                    "OwnText",
                    family == "Catalogs",
                );
                children.push_str(&owner_members::builtin_attributes(
                    base * 100,
                    family == "Catalogs",
                ));
                children.push_str(&owner_members::section_xml(
                    family,
                    "CovTemplate",
                    base * 10,
                    9,
                    true,
                ));
                xml = owner_members::append_children(&String::from_utf8(xml).unwrap(), &children)
                    .into_bytes();
            }
            files.push((source.join(&relative), Arc::new(xml)));
        }
    }
    let owners = if static_registry {
        let result = static_registry_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut config,
            &mut files,
        );
        files[0].1 = Arc::new(config.clone());
        result
    } else {
        Vec::new()
    };
    if let Some(case) = defined {
        defined_type_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut config,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(config.clone());
    }
    if let Some(case) = information_registers {
        information_register_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut config,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(config.clone());
    }
    if let Some(case) = accumulation_registers {
        accumulation_register_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut config,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(config.clone());
    }
    if commands {
        initial_commands::append(
            &fixtures,
            &source,
            profile == BootstrapProfile::Platform85,
            physical,
            &mut config,
            &mut files,
        );
    }
    if let Some(mode) = common_attributes {
        common_attribute_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut config,
            &mut files,
            mode,
        );
        files[0].1 = Arc::new(config.clone());
    }
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(&config).unwrap();
    let mut staged = vec![
        row("root", deflate(&root::root_row(&facts)).unwrap(), clock),
        row(
            "version",
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
            clock,
        ),
    ];
    for entry in context.index.objects.values() {
        let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
        let plain = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        staged.push(row(&entry.uuid, deflate(&plain).unwrap(), clock));
        if entry.kind == "CommonModule" {
            let module =
                std::fs::read(source.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"))
                    .unwrap();
            let packed =
                ibcmd_module_blob::pack_module_blob_bytes_base_free(&module, None).unwrap();
            staged.push(row(&format!("{}.0", entry.uuid), packed.blob, clock));
        }
    }
    if commands {
        let module =
            ibcmd_module_blob::pack_module_blob_bytes_base_free(initial_commands::MODULE, None)
                .unwrap();
        staged.push(row(
            &format!("{}.2", Uuid::from_u128(initial_commands::COMMAND_BASE)),
            module.blob,
            clock,
        ));
        staged.push(row(
            &format!("{}.0", Uuid::from_u128(initial_commands::PICTURE_ID)),
            deflate(
                format!(
                    "{{1,{{0,0,-1,-1}},{{{{#base64:{}}}}}}}",
                    initial_commands::PNG_BASE64
                )
                .as_bytes(),
            )
            .unwrap(),
            clock,
        ));
    }
    let names = staged.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    staged.push(row(
        "versions",
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        clock,
    ));
    let schema = if physical {
        include_bytes!("../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt").to_vec()
    } else {
        storage::EMPTY_GENERATION.to_vec()
    };
    let names = if physical {
        include_bytes!("../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt").as_slice()
    } else {
        b"{52,{0}}"
    };
    let params = vec![
        row("DBNames", deflate(names).unwrap(), clock),
        row("unrelated-params", vec![7, 8, 9], clock),
    ];
    (
        ConfigurationSnapshot {
            active: vec![],
            staged,
            params,
            files: vec![row("unrelated-file", vec![1, 2, 3], clock)],
            published_schema: schema.clone(),
            schema_storage: vec![SchemaState {
                id: 0,
                status: storage::STATUS_IDLE,
                current_schema: schema.clone(),
                new_generation_created: storage::EMPTY_GENERATION.to_vec(),
                new_generation_dropped: storage::EMPTY_GENERATION.to_vec(),
            }],
        },
        owners,
    )
}

#[test]
fn first_publication_accumulation_registers_share_typed_backend_plans() {
    use accumulation_register_source::Case;
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        postgres::Renderer,
        schema::{create_index_sql, create_table_sql},
    };
    use std::collections::BTreeMap;
    let pg = Renderer::new(63).unwrap();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for &case in accumulation_register_source::CONTROL_CASES {
            let mut reference = None;
            let mixed = case == Case::Composition;
            for clock in [
                StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
                StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
                StoredTimestamp::SqlServer("4026-12-01T22:30:00".into()),
            ] {
                let (source, _) = staged_configuration_additions(
                    profile,
                    &clock,
                    true,
                    false,
                    false,
                    None,
                    (
                        mixed.then_some(information_register_source::Case::Recorders),
                        Some(case),
                        false,
                        None,
                    ),
                );
                let before = source.clone();
                let result = plan_first(
                    &source,
                    &BootstrapOptions {
                        profile,
                        ..Default::default()
                    },
                    &clock,
                );
                assert_eq!(source, before);
                if matches!(case, Case::LobDimension | Case::MissingRecorder) {
                    assert!(result.is_err(), "{profile:?}/{case:?}/{clock:?}");
                    continue;
                }
                let plan = result.unwrap();
                plan.require_source(&source).unwrap();
                let output = plan.output();
                assert_eq!(output.active, source.staged);
                assert!(output.staged.is_empty());
                assert_eq!(
                    output.schema_storage[0].current_schema,
                    output.published_schema
                );
                assert!(source.files.iter().all(|row| output.files.contains(row)));
                assert!(output.params.contains(source.params.last().unwrap()));
                let payloads = output
                    .params
                    .iter()
                    .filter(|r| r.name.ends_with(".si") || r.name == "DBNames")
                    .map(|r| (r.name.clone(), inflate_complete_row(&r.bytes).unwrap()))
                    .collect::<BTreeMap<_, _>>();
                assert_eq!(payloads.len(), 17);
                assert!(
                    plan.created_tables()
                        .iter()
                        .any(|t| t.name.starts_with("_AccumRgOpt"))
                );
                for table in plan.created_tables() {
                    let pg_ddl = pg.create_table(table, "NG").unwrap().join("\n");
                    let ms_ddl = create_table_sql(table, "NG");
                    assert!(pg_ddl.contains(&format!("{}ng", table.name.to_ascii_lowercase())));
                    assert!(ms_ddl.contains(&format!("{}NG", table.name)));
                    for index in &table.indexes {
                        assert!(create_index_sql(&table.name, index, "NG").contains(&index.name));
                    }
                }
                let split = matches!(case, Case::All | Case::SplitMembers);
                assert_eq!(plan.initial_rows().len(), usize::from(split));
                if split {
                    let seed = &plan.initial_rows()[0];
                    assert!(seed.table().starts_with("_AccumRgOpt"));
                    let date =
                        ibcmd_restructure::initial::InitialDateTime::new([3999, 11, 1, 0, 0, 0])
                            .unwrap();
                    assert_eq!(
                        seed.rows()[0][6],
                        ibcmd_restructure::initial::InitialValue::LogicalDateTime(date)
                    );
                }
                let model = (
                    plan.created_tables().to_vec(),
                    plan.initial_rows().to_vec(),
                    output.published_schema.clone(),
                    payloads,
                );
                if let Some(expected) = &reference {
                    assert_eq!(&model, expected, "{profile:?}/{case:?}/{clock:?}");
                } else {
                    reference = Some(model);
                }
                let mut drift = source;
                drift.staged[0].attributes += 1;
                assert!(plan.require_source(&drift).is_err());
            }
        }
    }
}

#[test]
fn first_publication_information_registers_share_exact_backend_plans() {
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use information_register_source::Case;
    use std::collections::BTreeMap;

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for case in [
            Case::Plain,
            Case::Periodic,
            Case::Recorders,
            Case::Types,
            Case::Complete,
        ] {
            let mut reference = None;
            for clock in [
                StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
                StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
                StoredTimestamp::SqlServer("4026-12-01T22:30:00".into()),
            ] {
                let (source, _) = staged_configuration_additions(
                    profile,
                    &clock,
                    case == Case::Complete,
                    case == Case::Complete,
                    false,
                    None,
                    (Some(case), None, false, None),
                );
                let preimage = source.clone();
                let plan = plan_first(
                    &source,
                    &BootstrapOptions {
                        profile,
                        ..Default::default()
                    },
                    &clock,
                )
                .unwrap();
                plan.require_source(&source).unwrap();
                assert_eq!(source, preimage);
                let output = plan.output();
                assert_eq!(output.active, source.staged);
                assert!(output.staged.is_empty());
                assert_eq!(
                    output.schema_storage[0].current_schema,
                    output.published_schema
                );
                assert!(source.files.iter().all(|row| output.files.contains(row)));
                assert!(output.params.contains(source.params.last().unwrap()));
                let payloads = output
                    .params
                    .iter()
                    .filter(|r| r.name.ends_with(".si") || r.name == "DBNames")
                    .map(|r| (r.name.clone(), inflate_complete_row(&r.bytes).unwrap()))
                    .collect::<BTreeMap<_, _>>();
                assert_eq!(payloads.len(), 17);
                assert!(
                    plan.created_tables()
                        .iter()
                        .any(|table| table.name.starts_with("_InfoRg"))
                );
                assert!(plan.initial_rows().is_empty());
                let model = (
                    plan.created_tables().to_vec(),
                    output.published_schema.clone(),
                    payloads,
                );
                if let Some(expected) = &reference {
                    assert_eq!(&model, expected, "{profile:?}/{case:?}/{clock:?}");
                } else {
                    reference = Some(model);
                }
                let mut drift = source;
                drift.staged[0].attributes += 1;
                assert!(plan.require_source(&drift).is_err());
            }
        }
    }
}

#[test]
fn first_publication_common_attributes_share_exact_backend_plans() {
    use accumulation_register_source::Case as Accumulation;
    use common_attribute_source::Mode;
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row, names::DbNames, postgres::Renderer,
        schema::create_table_sql,
    };
    use std::collections::BTreeMap;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        // Ordinary shared fields across all four physical owner families,
        // separate indexed document/accumulation identities, and refusal of
        // an unmeasured indexed information-register combination.
        for (mode, ir, ar, refusal) in [
            (Mode::Automatic, true, Some(Accumulation::Plain), None),
            (Mode::PlainIndex, false, Some(Accumulation::Plain), None),
            (Mode::Indexed, false, None, None),
            (Mode::Composite, false, None, None),
            (
                Mode::PlainIndex,
                true,
                None,
                Some("indexed information register"),
            ),
            (
                Mode::Indexed,
                false,
                Some(Accumulation::Plain),
                Some("additional-order accumulation register"),
            ),
            (
                Mode::PlainIndex,
                false,
                Some(Accumulation::SplitMembers),
                Some("shared-indexed totals-splitting"),
            ),
            (Mode::Separation, false, None, Some("data-separation")),
            (
                Mode::SeparationIndependent,
                false,
                None,
                Some("complete verified system schema"),
            ),
            (
                Mode::SeparationSimultaneous,
                false,
                None,
                Some("complete verified system schema"),
            ),
            (
                Mode::SeparationMissingUse,
                false,
                None,
                Some("no use SessionParameter"),
            ),
            (
                Mode::SeparationWrongValue,
                false,
                None,
                Some("value parameter type differs"),
            ),
            (
                Mode::SeparationWrongUse,
                false,
                None,
                Some("use parameter must have"),
            ),
        ] {
            let mut canonical = None;
            for clock in [
                StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
                StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
                StoredTimestamp::SqlServer("4026-12-01T22:30:00".into()),
            ] {
                let (source, _) = staged_configuration_additions(
                    profile,
                    &clock,
                    true,
                    true,
                    false,
                    None,
                    (
                        ir.then_some(information_register_source::Case::Plain),
                        ar,
                        false,
                        Some(mode),
                    ),
                );
                let before = source.clone();
                let result = plan_first(
                    &source,
                    &BootstrapOptions {
                        profile,
                        ..Default::default()
                    },
                    &clock,
                );
                assert_eq!(before, source);
                if let Some(reason) = refusal {
                    let error = format!("{:#}", result.unwrap_err());
                    assert!(error.contains(reason), "{error}");
                    continue;
                }
                let plan = result.unwrap();
                plan.require_source(&source).unwrap();
                let output = plan.output();
                assert_eq!(output.active, source.staged);
                assert!(output.staged.is_empty());
                let service = output
                    .params
                    .iter()
                    .filter(|r| r.name.ends_with(".si") || r.name == "DBNames")
                    .map(|r| (r.name.clone(), inflate_complete_row(&r.bytes).unwrap()))
                    .collect::<BTreeMap<_, _>>();
                assert_eq!(service.len(), 17);
                let names = DbNames::parse(&service["DBNames"]).unwrap();
                let id = Uuid::from_u128(if mode == Mode::Automatic || mode == Mode::Indexed {
                    0x820002
                } else {
                    0x820001
                })
                .to_string();
                let column_prefix = format!("_Fld{}", names.number_of(&id, "Fld").unwrap());
                let pg = Renderer::new(63).unwrap();
                for prefix in ["_Reference", "_Document", "_InfoRg", "_AccumRg"] {
                    if (prefix == "_InfoRg" && !ir) || (prefix == "_AccumRg" && ar.is_none()) {
                        continue;
                    }
                    assert!(
                        plan.created_tables()
                            .iter()
                            .filter(|table| table.name.starts_with(prefix)
                                && !table.name.contains("_VT"))
                            .any(|table| table
                                .columns
                                .iter()
                                .any(|col| col.name.starts_with(&column_prefix))),
                        "{profile:?}/{mode:?}/{prefix}"
                    );
                }
                for table in plan.created_tables() {
                    assert!(
                        pg.create_table(table, "NG")
                            .unwrap()
                            .join("\n")
                            .contains(&table.name.to_ascii_lowercase())
                    );
                    assert!(create_table_sql(table, "NG").contains(&table.name));
                }
                if mode == Mode::PlainIndex {
                    assert!(names.number_of(&id, "ByField").is_some());
                    assert!(names.number_of(&id, "ByProperty").is_some());
                }
                let model = (
                    plan.created_tables().to_vec(),
                    plan.initial_rows().to_vec(),
                    output.published_schema.clone(),
                    service,
                );
                if let Some(expected) = &canonical {
                    assert_eq!(&model, expected);
                } else {
                    canonical = Some(model);
                }
            }
        }
    }
}

#[test]
fn first_publication_commands_exact_portable_backend_plans() {
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::{CACHE_E05C0074, rows},
    };
    use std::collections::BTreeMap;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (physical, accumulation) in [
            (false, None),
            (true, None),
            (true, Some(accumulation_register_source::Case::SplitMembers)),
        ] {
            let mut canonical = None;
            for clock in [
                StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
                StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
                StoredTimestamp::SqlServer("4026-12-01T22:30:00".into()),
            ] {
                let options = BootstrapOptions {
                    profile,
                    ..Default::default()
                };
                let (control, _) = staged_configuration_additions(
                    profile,
                    &clock,
                    physical,
                    false,
                    false,
                    None,
                    (None, accumulation, false, None),
                );
                let (source, _) = staged_configuration_additions(
                    profile,
                    &clock,
                    physical,
                    false,
                    false,
                    None,
                    (None, accumulation, true, None),
                );
                let preimage = source.clone();
                let before = plan_first(&control, &options, &clock).unwrap();
                let after = plan_first(&source, &options, &clock).unwrap();
                after.require_source(&source).unwrap();
                assert_eq!(source, preimage);
                let output = after.output();
                assert_eq!(output.active, source.staged);
                assert!(output.staged.is_empty());
                assert_eq!(output.published_schema, before.output().published_schema);
                assert_eq!(after.created_tables(), before.created_tables());
                assert_eq!(after.initial_rows(), before.initial_rows());
                assert!(source.files.iter().all(|r| output.files.contains(r)));
                assert!(output.params.contains(source.params.last().unwrap()));
                let payloads = |s: &ConfigurationSnapshot| {
                    s.params
                        .iter()
                        .filter(|r| r.name.ends_with(".si") || r.name == "DBNames")
                        .map(|r| (r.name.clone(), inflate_complete_row(&r.bytes).unwrap()))
                        .collect::<BTreeMap<_, _>>()
                };
                let old = payloads(before.output());
                let new = payloads(output);
                assert_eq!(
                    new.iter()
                        .filter(|(k, v)| old[*k] != **v)
                        .map(|(k, _)| k.as_str())
                        .collect::<Vec<_>>(),
                    [rows::REGISTRY, rows::HELP_PROPS, CACHE_E05C0074]
                );
                if let Some(expected) = &canonical {
                    assert_eq!(&new, expected);
                } else {
                    canonical = Some(new);
                }
                let state = output.validate().unwrap();
                assert!(state.staged.is_none());
                assert!(plan_first(output, &options, &clock).is_err());
                let mut drift = source;
                let module = format!("{}.2", Uuid::from_u128(initial_commands::COMMAND_BASE));
                let malformed = deflate(b"{not-a-module}").unwrap();
                let r = drift.staged.iter_mut().find(|r| r.name == module).unwrap();
                r.data_size = malformed.len() as u64;
                r.bytes = malformed;
                assert!(after.require_source(&drift).is_err());
                assert!(plan_first(&drift, &options, &clock).is_err());
            }
        }
    }
}

#[test]
fn first_publication_defined_type_domains_share_identical_backend_semantics() {
    use defined_type_source::Case;
    use ibcmd_restructure::{
        brace::NIL_UUID, configuration_service::inflate_complete_row, names::DbNames,
        service_cache::rows,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut all_models = std::collections::BTreeMap::new();
        for clock in [
            StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
            StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
            StoredTimestamp::SqlServer("4026-12-01T22:30:00".into()),
        ] {
            let options = BootstrapOptions {
                profile,
                ..Default::default()
            };
            let mut direct_model = None;
            let mut mixed_control = None;
            for case in [
                Case::Standalone,
                Case::MixedControl,
                Case::MixedDefined,
                Case::DirectConsumers,
                Case::AliasConsumers,
            ] {
                let physical = case != Case::Standalone;
                let (source, _) = staged_configuration_cohort(
                    profile,
                    &clock,
                    physical,
                    false,
                    false,
                    Some(case),
                );
                let old = source.clone();
                let after = plan_first(&source, &options, &clock).unwrap();
                after.require_source(&source).unwrap();
                assert_eq!(source, old);
                assert_eq!(after.output().active, source.staged);
                assert!(after.output().staged.is_empty());
                assert_eq!(
                    after.output().schema_storage[0].current_schema,
                    after.output().published_schema
                );
                assert_eq!(
                    after
                        .output()
                        .params
                        .iter()
                        .find(|r| r.name == "unrelated-params"),
                    source.params.last()
                );
                assert_eq!(
                    after
                        .output()
                        .files
                        .iter()
                        .find(|r| r.name == "unrelated-file"),
                    source.files.first()
                );
                let payloads = after
                    .output()
                    .params
                    .iter()
                    .filter(|r| r.name.ends_with(".si") || r.name == "DBNames")
                    .map(|r| (r.name.clone(), inflate_complete_row(&r.bytes).unwrap()))
                    .collect::<std::collections::BTreeMap<_, _>>();
                assert_eq!(payloads.len(), 17);
                let names = DbNames::parse(&payloads["DBNames"]).unwrap();
                let tables = after.created_tables().to_vec();
                if case == Case::Standalone {
                    assert!(tables.is_empty());
                    assert_eq!(names.max, 53);
                    assert_eq!(names.number_of(NIL_UUID, "Consts"), Some(53));
                    assert_eq!(after.output().published_schema, source.published_schema);
                    assert!(
                        after
                            .output()
                            .params
                            .iter()
                            .any(|row| row.name == "DBNamesVersion-DBNames")
                    );
                }
                let model = (tables, after.output().published_schema.clone(), payloads);
                match case {
                    Case::MixedControl => mixed_control = Some(model.clone()),
                    Case::MixedDefined => {
                        let before = mixed_control.as_ref().unwrap();
                        assert_eq!(before.0, model.0);
                        assert_eq!(before.1, model.1);
                        for (name, bytes) in &before.2 {
                            if ![rows::REGISTRY, rows::TYPE_INDEX, rows::TYPE_SETS]
                                .contains(&name.as_str())
                            {
                                assert_eq!(&model.2[name], bytes, "{name}");
                            }
                        }
                    }
                    Case::DirectConsumers => direct_model = Some(model.clone()),
                    Case::AliasConsumers => {
                        let direct = direct_model.as_ref().unwrap();
                        assert_eq!(model.0, direct.0);
                        assert_eq!(model.1, direct.1);
                        assert_ne!(model.2[rows::HELP_PROPS], direct.2[rows::HELP_PROPS]);
                        for (name, bytes) in &direct.2 {
                            if name != rows::HELP_PROPS {
                                assert_eq!(&model.2[name], bytes, "{name}");
                            }
                        }
                    }
                    Case::Standalone => {}
                }
                if let Some(expected) = all_models.get(&format!("{case:?}")) {
                    assert_eq!(&model, expected);
                } else {
                    all_models.insert(format!("{case:?}"), model);
                }
                let mut drift = source;
                drift.staged[0].attributes += 1;
                assert!(after.require_source(&drift).is_err());
            }
        }
    }
}

#[test]
fn first_publication_static_registry_has_identical_portable_sql_semantics() {
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};
    use ibcmd_restructure::service_cache::rows::REGISTRY;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for clock in [
            StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
            StoredTimestamp::SqlServer("4026-12-01T22:30:00".into()),
        ] {
            let options = BootstrapOptions {
                profile,
                ..Default::default()
            };
            let (control, _) = staged_configuration_with_registry(profile, &clock, true, false);
            let (source, owners) = staged_configuration_with_registry(profile, &clock, true, true);
            let preimage = source.clone();
            let before = plan_first(&control, &options, &clock).unwrap();
            let after = plan_first(&source, &options, &clock).unwrap();
            assert_eq!(source, preimage);
            after.require_source(&source).unwrap();
            assert_eq!(after.output().active, source.staged);
            assert!(after.output().staged.is_empty());
            assert_eq!(after.created_tables(), before.created_tables());
            assert_eq!(after.created_tables().len(), 2);
            assert_eq!(
                after.output().published_schema,
                before.output().published_schema
            );
            let payloads = |s: &ConfigurationSnapshot| {
                s.params
                    .iter()
                    .filter(|row| row.name.ends_with(".si") || row.name == "DBNames")
                    .map(|row| (row.name.clone(), inflate_complete_row(&row.bytes).unwrap()))
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            let mut expected = payloads(before.output());
            let mut actual = payloads(after.output());
            let registry = actual.remove(REGISTRY).unwrap();
            expected.remove(REGISTRY).unwrap();
            assert_eq!(actual, expected);
            let row = |name: &str| source.staged.iter().find(|row| row.name == name).unwrap();
            let root_id = parse_root_plain(&inflate_complete_row(&row("root").bytes).unwrap())
                .unwrap()
                .configuration_uuid;
            let tree = ibcmd_restructure::brace::parse_row_strict(
                &inflate_complete_row(&row(&root_id).bytes).unwrap(),
            )
            .unwrap();
            static_registry_source::assert_registry(&tree, &registry, &owners);
            assert_eq!(
                after
                    .output()
                    .params
                    .iter()
                    .find(|row| row.name == "unrelated-params"),
                source.params.last()
            );
            assert_eq!(
                after
                    .output()
                    .files
                    .iter()
                    .find(|row| row.name == "unrelated-file"),
                source.files.first()
            );
            let mut drift = source;
            drift
                .staged
                .iter_mut()
                .find(|r| r.name == owners[0].uuid)
                .unwrap()
                .attributes += 1;
            assert!(after.require_source(&drift).is_err());
        }
    }
}

#[test]
fn first_publication_inline_members_share_one_complete_plan_on_all_backend_clocks() {
    use ibcmd_restructure::schema::SqlType;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut reference = None;
        for clock in [
            StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
            StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
            StoredTimestamp::SqlServer("2026-12-01T22:30:00".into()),
        ] {
            let source = staged_configuration_members(profile, &clock, true, true);
            let previous = source.clone();
            let options = BootstrapOptions {
                profile,
                ..Default::default()
            };
            let plan = plan_first(&source, &options, &clock).unwrap();
            plan.require_source(&source).unwrap();
            assert_eq!(source, previous);
            assert_eq!(plan.created_tables().len(), 4);
            assert_eq!(
                plan.created_tables()
                    .iter()
                    .filter(|table| table
                        .columns
                        .iter()
                        .any(|column| column.name.starts_with("_LineNo")
                            && column.sql_type == SqlType::Numeric(9, 0)))
                    .count(),
                2
            );
            assert_eq!(plan.output().staged.len(), 0);
            assert_eq!(plan.output().active, source.staged);
            assert_eq!(
                plan.output().published_schema,
                plan.output().schema_storage[0].current_schema
            );
            assert_eq!(
                plan.output()
                    .params
                    .iter()
                    .find(|r| r.name == "unrelated-params"),
                source.params.last()
            );
            assert_eq!(
                plan.output()
                    .files
                    .iter()
                    .find(|r| r.name == "unrelated-file"),
                source.files.first()
            );
            let model = (
                plan.created_tables().to_vec(),
                plan.output().published_schema.clone(),
            );
            if let Some(reference) = &reference {
                assert_eq!(&model, reference);
            } else {
                reference = Some(model);
            }
            let mut drift = source;
            drift.staged[0].attributes += 1;
            assert!(plan.require_source(&drift).is_err());
        }
    }
}

#[test]
fn first_publication_binds_physical_tables_and_schema_to_the_same_output() {
    use ibcmd_restructure::names::DbNames;
    use ibcmd_restructure::schema::DbSchema;
    let clock = StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into());
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = staged_configuration(profile, &clock, true);
        let before = source.clone();
        let options = BootstrapOptions {
            profile,
            ..Default::default()
        };
        let plan = plan_first(&source, &options, &clock).unwrap();
        assert_eq!(source, before);
        assert_eq!(plan.created_tables().len(), 2);
        assert_eq!(
            plan.output().schema_storage[0].current_schema,
            plan.output().published_schema
        );
        assert_eq!(
            DbSchema::parse(&plan.output().published_schema)
                .unwrap()
                .len(),
            DbSchema::parse(&source.published_schema).unwrap().len() + 2
        );
        let names = plan
            .output()
            .params
            .iter()
            .find(|r| r.name == "DBNames")
            .unwrap();
        let after = DbNames::parse_row(&names.bytes).unwrap();
        let before_names = DbNames::parse_row(&source.params[0].bytes).unwrap();
        assert!(after.entries.starts_with(&before_names.entries));
        assert_eq!(after.max, before_names.max + 4);
        assert!(
            plan.output()
                .params
                .iter()
                .any(|r| r.name == "DBNamesVersion-DBNames")
        );
        plan.require_source(&source).unwrap();
    }
}

#[test]
fn first_publication_binds_complete_stage_and_preserves_unrelated_bytes() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for clock in [
            StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
            StoredTimestamp::PostgreSql("2026-12-01T22:30:00".into()),
            StoredTimestamp::SqlServer("2026-12-01T22:30:00".into()),
        ] {
            let source = first_stage(profile, &clock);
            let preimage = source.clone();
            let options = BootstrapOptions {
                profile,
                ..Default::default()
            };
            let plan = plan_first(&source, &options, &clock).unwrap();
            plan.require_source(&source).unwrap();
            assert_eq!(source, preimage);
            assert!(plan.output().staged.is_empty());
            assert_eq!(plan.output().active, preimage.staged);
            assert!(plan.created_tables().is_empty());
            assert_eq!(
                plan.output()
                    .params
                    .iter()
                    .filter(|r| r.name.ends_with(".si"))
                    .count(),
                16
            );
            assert_eq!(
                plan.output()
                    .params
                    .iter()
                    .find(|r| r.name == "unrelated-params"),
                preimage.params.last()
            );
            assert_eq!(
                plan.output()
                    .files
                    .iter()
                    .find(|r| r.name == "unrelated-file"),
                preimage.files.first()
            );
            assert!(
                plan.output()
                    .files
                    .iter()
                    .any(|r| r.name == "MobileVersions.dat")
            );
            assert!(!plan.preserved_platform_state().is_empty());
            assert!(plan_first(plan.output(), &options, &clock).is_err());
            let mut drift = source;
            drift.staged[0].attributes += 1;
            assert!(plan.require_source(&drift).is_err());
        }
    }
}

#[test]
fn first_publication_refuses_nonempty_deletion_stage_and_wrong_backend_clock() {
    let clock = StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]);
    let source = first_stage(BootstrapProfile::Platform85, &clock);
    let options = BootstrapOptions::default();
    assert!(
        plan_first(
            &source,
            &options,
            &StoredTimestamp::SqlServer("clock".into())
        )
        .is_err()
    );
    let mut malformed = source.clone();
    malformed
        .staged
        .push(row("deleted", deflate(b"{1,unexpected}").unwrap(), &clock));
    assert!(plan_first(&malformed, &options, &clock).is_err());
    let mut empty_marker = source;
    empty_marker
        .staged
        .push(row("deleted", deflate(b"0").unwrap(), &clock));
    let plan = plan_first(&empty_marker, &options, &clock).unwrap();
    assert!(!plan.output().active.iter().any(|r| r.name == "deleted"));
}

#[test]
fn first_publication_refuses_unresolved_schema_and_preserves_schema_framing() {
    let clock = StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]);
    let mut source = first_stage(BootstrapProfile::Platform85, &clock);
    let options = BootstrapOptions::default();
    source.published_schema.extend_from_slice(b"\r\n");
    source.schema_storage[0].current_schema = source.published_schema.clone();
    let plan = plan_first(&source, &options, &clock).unwrap();
    assert_eq!(plan.output().published_schema, source.published_schema);
    assert_eq!(plan.output().schema_storage, source.schema_storage);
    source.schema_storage.push(SchemaState {
        id: 1,
        ..source.schema_storage[0].clone()
    });
    assert!(plan_first(&source, &options, &clock).is_err());
}

fn staged_subsystems(
    profile: BootstrapProfile,
    clock: &StoredTimestamp,
    physical: bool,
) -> ConfigurationSnapshot {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let modern = profile == BootstrapProfile::Platform85;
    let (source, version) = if modern {
        (fixtures.join("tiny-source"), "2.21")
    } else {
        (fixtures.join("empty-xml-8.3.27"), "2.20")
    };
    let mut config = std::fs::read(source.join("Configuration.xml")).unwrap();
    if !modern {
        config = String::from_utf8(config)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
            )
            .into_bytes();
    }
    if physical {
        config = String::from_utf8(config)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<Catalog>CovTemplate</Catalog><Document>CovTemplate</Document></ChildObjects>",
            )
            .into_bytes();
    }
    let mut files = vec![(source.join("Configuration.xml"), Arc::new(config.clone()))];
    for item in std::fs::read_dir(source.join("Languages")).unwrap() {
        let path = item.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "xml") {
            files.push((path.clone(), Arc::new(std::fs::read(&path).unwrap())));
        }
    }
    let module_xml = std::fs::read_to_string(
        fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка.xml"),
    )
    .unwrap()
    .replace("version=\"2.21\"", &format!("version=\"{version}\""));
    files.push((
        source.join("CommonModules/ФайловаяБазаПроверка.xml"),
        Arc::new(module_xml.into_bytes()),
    ));
    if physical {
        let coverage = fixtures.join("../1c-fixtures/coverage");
        for (family, folder) in [("Catalogs", "catalogs"), ("Documents", "documents")] {
            let native = if modern {
                coverage.join("8.5.1.1529/combined")
            } else {
                coverage.join("8.3.27.2342").join(folder)
            };
            let relative = format!("{family}/CovTemplate.xml");
            let xml = std::fs::read(native.join("native").join(&relative)).unwrap();
            files.push((source.join(&relative), Arc::new(xml)));
        }
    }
    initial_subsystems::append(
        &fixtures,
        &source,
        modern,
        physical,
        &mut config,
        &mut files,
    );
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(&config).unwrap();
    let mut staged = vec![
        row("root", deflate(&root::root_row(&facts)).unwrap(), clock),
        row(
            "version",
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
            clock,
        ),
    ];
    for entry in context.index.objects.values() {
        let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
        let plain = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        staged.push(row(&entry.uuid, deflate(&plain).unwrap(), clock));
        if entry.kind == "CommonModule" {
            let module = std::fs::read(
                fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
            )
            .unwrap();
            let packed =
                ibcmd_module_blob::pack_module_blob_bytes_base_free(&module, None).unwrap();
            staged.push(row(&format!("{}.0", entry.uuid), packed.blob, clock));
        }
    }
    staged.push(row(
        &format!("{}.0", Uuid::from_u128(initial_subsystems::PICTURE_ID)),
        deflate(
            format!(
                "{{1,{{0,0,-1,-1}},{{{{#base64:{}}}}}}}",
                initial_commands::PNG_BASE64
            )
            .as_bytes(),
        )
        .unwrap(),
        clock,
    ));
    staged.push(row(
        &format!("{}.1", initial_subsystems::FLAG_SUBSYSTEM_UUIDS[7]),
        deflate(initial_subsystems::COMMAND_INTERFACE_PAYLOAD).unwrap(),
        clock,
    ));
    let names = staged.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    staged.push(row(
        "versions",
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        clock,
    ));
    let schema = if physical {
        include_bytes!("../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt").to_vec()
    } else {
        storage::EMPTY_GENERATION.to_vec()
    };
    let db_names = if physical {
        include_bytes!("../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt").as_slice()
    } else {
        b"{52,{0}}"
    };
    ConfigurationSnapshot {
        active: vec![],
        staged,
        params: vec![
            row("DBNames", deflate(db_names).unwrap(), clock),
            row("unrelated-params", vec![7, 8, 9], clock),
        ],
        files: vec![row("unrelated-file", vec![4, 5, 6], clock)],
        published_schema: schema.clone(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: storage::STATUS_IDLE,
            current_schema: schema,
            new_generation_created: storage::EMPTY_GENERATION.to_vec(),
            new_generation_dropped: storage::EMPTY_GENERATION.to_vec(),
        }],
    }
}

#[test]
fn first_publication_supports_subsystems_across_all_backends_and_profiles() {
    use ibcmd_restructure::service_cache::{CACHE_C40AAFD6, rows};
    use ibcmd_restructure_engine::restructure::names::inflate;

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for physical in [false, true] {
            for clock in [
                StoredTimestamp::File([1, 2, 3, 4, 5, 6, 7]),
                StoredTimestamp::PostgreSql("2026-12-07T21:00:00".into()),
                StoredTimestamp::SqlServer("2026-12-07T21:00:00".into()),
            ] {
                let source = staged_subsystems(profile, &clock, physical);
                let preimage = source.clone();
                let options = BootstrapOptions {
                    profile,
                    ..Default::default()
                };
                let plan = plan_first(&source, &options, &clock).unwrap();
                plan.require_source(&source).unwrap();
                assert!(plan.output().staged.is_empty());
                assert_eq!(plan.output().active, preimage.staged);
                assert_eq!(plan.created_tables().len(), if physical { 2 } else { 0 });
                let si_count = plan
                    .output()
                    .params
                    .iter()
                    .filter(|r| r.name.ends_with(".si"))
                    .count();
                assert_eq!(si_count, 16);
                let c40 = inflate(
                    &plan
                        .output()
                        .params
                        .iter()
                        .find(|r| r.name == CACHE_C40AAFD6)
                        .unwrap()
                        .bytes,
                )
                .unwrap();
                let c40_text = String::from_utf8(c40).unwrap();
                assert!(c40_text.contains(initial_subsystems::GRANDCHILD_UUID));
                assert!(c40_text.contains(initial_subsystems::EXTRA_9_UUID));
                let reg = inflate(
                    &plan
                        .output()
                        .params
                        .iter()
                        .find(|r| r.name == rows::REGISTRY)
                        .unwrap()
                        .bytes,
                )
                .unwrap();
                let reg_text = String::from_utf8(reg).unwrap();
                assert!(reg_text.contains(initial_subsystems::CHILD_1_UUID));
                assert!(reg_text.contains(initial_subsystems::SHARED_LEAF_A_UUID));
                assert!(reg_text.contains(initial_subsystems::SHARED_LEAF_B_UUID));
            }
        }
    }
}
