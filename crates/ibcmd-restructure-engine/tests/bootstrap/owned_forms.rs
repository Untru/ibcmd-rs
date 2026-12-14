use super::*;

fn owned_input(profile: BootstrapProfile, include_help: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        Some(1),
        true,
        Some(MemberSource {
            line_length: 9,
            full_types: false,
        }),
        SourceAdditions {
            owned_forms: Some(include_help),
            ..Default::default()
        },
    )
    .0
}

#[test]
fn initial_owned_managed_forms_are_bound_to_their_physical_owners() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = owned_input(profile, false);
        let mut opts = options();
        opts.profile = profile;
        let result = plan(&input, &opts)
            .expect("declared owned managed forms need complete first service state");
        assert_eq!(result.created_tables.len(), 4);
        let properties =
            ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::parse(
                &inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == ibcmd_restructure::service_cache::rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
        let registry = ibcmd_restructure_engine::si::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        let owner_order = [
            descriptor_names(&input, "Catalog").remove(0),
            descriptor_names(&input, "Document").remove(0),
            Uuid::from_u128(900000).to_string(),
            Uuid::from_u128(900001).to_string(),
            ibcmd_restructure::brace::NIL_UUID.to_owned(),
        ];
        let expected = ibcmd_restructure_engine::restructure::caches::order::iteration_order(
            owner_order.iter().map(String::as_str),
        )
        .unwrap();
        assert_eq!(
            properties
                .entries
                .iter()
                .map(|entry| entry.key.as_str())
                .collect::<Vec<_>>(),
            expected,
            "owned role keys follow the complete physical-owner pass, independently from registry preorder"
        );
        for id in [900000, 900001] {
            let uuid = Uuid::from_u128(id).to_string();
            let name = format!("{uuid}.0");
            assert!(result.asset_rows.contains(&name));
            assert_eq!(
                properties
                    .entries
                    .iter()
                    .find(|entry| entry.key == uuid)
                    .unwrap()
                    .props,
                vec![
                    (
                        "1".to_owned(),
                        ibcmd_metadata_model::metadata_model::brace::Brace::List(vec![
                            ibcmd_metadata_model::metadata_model::brace::Brace::str("B"),
                            ibcmd_metadata_model::metadata_model::brace::Brace::num(1)
                        ])
                    ),
                    (
                        "16".to_owned(),
                        ibcmd_metadata_model::metadata_model::brace::Brace::List(vec![
                            ibcmd_metadata_model::metadata_model::brace::Brace::str("N"),
                            ibcmd_metadata_model::metadata_model::brace::Brace::num(4)
                        ])
                    ),
                ]
            );
            let record = registry
                .records
                .iter()
                .find(|record| record.uuid == uuid)
                .unwrap();
            let parent = registry
                .records
                .iter()
                .find(|parent| parent.uuid == record.parent)
                .unwrap();
            let kind = if id == 900000 { "Catalog" } else { "Document" };
            assert_eq!(parent.uuid, descriptor_names(&input, kind)[0]);
            let layout = ibcmd_restructure::descriptor::layout(kind).unwrap();
            let class = layout
                .collections
                .iter()
                .find_map(|(class, content)| {
                    matches!(content, ibcmd_restructure::descriptor::Coll::Forms).then_some(*class)
                })
                .unwrap();
            assert_eq!(registry.classes[record.kind], class);
        }
    }
}

fn set_owned_form_roles(input: &mut BootstrapInput, kind: &str, roles: &[&str]) {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize_row};
    use ibcmd_restructure_engine::restructure::caches::slots::{RecordMap, owner_record};
    let key = descriptor_names(input, kind).into_iter().next().unwrap();
    let mut tree = parse_row(&inflate(&input.staged_rows[&key]).unwrap()).unwrap();
    let (_, tag) = owner_record(&tree).unwrap();
    let map = RecordMap::new(kind, tag).unwrap();
    let Brace::List(fields) = &mut tree else {
        unreachable!()
    };
    let Brace::List(record) = &mut fields[1] else {
        unreachable!()
    };
    for (property, _) in ibcmd_restructure::service_cache::OWNED_FORM_REFERENCES {
        if let Some(slot) = map.names.get(property) {
            record[*slot] = Brace::atom(ibcmd_restructure::brace::NIL_UUID);
        }
    }
    let form = Uuid::from_u128(if kind == "Catalog" { 900000 } else { 900001 }).to_string();
    for property in roles {
        if let Some(slot) = map.names.get(property) {
            record[*slot] = Brace::atom(&form);
        }
    }
    input
        .staged_rows
        .insert(key, deflate(&serialize_row(&tree)).unwrap());
}

#[test]
fn owned_form_roles_follow_native_wire_values_and_collision_priority() {
    use ibcmd_restructure::service_cache::{OWNED_FORM_ROLE_PROPERTY, rows};
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    // Independent native27 isolated assignments and all ten role collisions.
    let cases: &[(&[&str], i64, Option<i64>)] = &[
        (&["DefaultObjectForm"], 0, Some(0)),
        (&["AuxiliaryObjectForm"], 0, Some(0)),
        (&["DefaultListForm"], 4, Some(4)),
        (&["AuxiliaryListForm"], 4, Some(4)),
        (&["DefaultChoiceForm"], 5, Some(5)),
        (&["AuxiliaryChoiceForm"], 5, Some(5)),
        (&["DefaultFolderForm"], 1, None),
        (&["AuxiliaryFolderForm"], 1, None),
        (&["DefaultFolderChoiceForm"], 6, None),
        (&["AuxiliaryFolderChoiceForm"], 6, None),
        (&["DefaultFolderForm", "AuxiliaryObjectForm"], 0, Some(0)),
        (&["DefaultListForm", "AuxiliaryObjectForm"], 0, Some(0)),
        (&["DefaultChoiceForm", "AuxiliaryObjectForm"], 0, Some(0)),
        (
            &["DefaultFolderChoiceForm", "AuxiliaryObjectForm"],
            0,
            Some(0),
        ),
        (&["DefaultListForm", "AuxiliaryFolderForm"], 4, Some(4)),
        (&["DefaultChoiceForm", "AuxiliaryFolderForm"], 5, Some(5)),
        (&["DefaultFolderChoiceForm", "AuxiliaryFolderForm"], 1, None),
        (&["DefaultChoiceForm", "AuxiliaryListForm"], 4, Some(4)),
        (
            &["DefaultFolderChoiceForm", "AuxiliaryListForm"],
            4,
            Some(4),
        ),
        (
            &["DefaultFolderChoiceForm", "AuxiliaryChoiceForm"],
            5,
            Some(5),
        ),
    ];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = owned_input(profile, false);
        let mut unreferenced = original.clone();
        for kind in ["Catalog", "Document"] {
            set_owned_form_roles(&mut unreferenced, kind, &[]);
        }
        let result = plan(
            &unreferenced,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let absent = HelpProps::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == rows::HELP_PROPS)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        for id in [900000, 900001] {
            assert!(
                !absent
                    .entries
                    .iter()
                    .any(|entry| entry.key == Uuid::from_u128(id).to_string())
            );
        }
        for (roles, catalog, document) in cases {
            let mut input = original.clone();
            for kind in ["Catalog", "Document"] {
                set_owned_form_roles(&mut input, kind, roles);
            }
            let result = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let props = HelpProps::parse(
                &inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            for (id, expected) in [(900000, Some(*catalog)), (900001, *document)] {
                let uuid = Uuid::from_u128(id).to_string();
                let actual = props
                    .entries
                    .iter()
                    .find(|entry| entry.key == uuid)
                    .map(|entry| {
                        let value = &entry
                            .props
                            .iter()
                            .find(|(key, _)| key == OWNED_FORM_ROLE_PROPERTY)
                            .unwrap()
                            .1;
                        value.as_list().unwrap()[1]
                            .as_atom()
                            .unwrap()
                            .parse::<i64>()
                            .unwrap()
                    });
                assert_eq!(actual, expected, "{profile:?} {roles:?} {id}");
            }
        }
    }
}

#[test]
fn owned_forms_refuse_missing_unbound_shared_and_corrupt_payloads() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = owned_input(profile, false);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let form = Uuid::from_u128(900000).to_string();
        let body = format!("{form}.0");
        for key in [&form, &body] {
            let mut missing = original.clone();
            missing.staged_rows.remove(key);
            regenerate_versions(&mut missing);
            assert!(plan(&missing, &opts).is_err(), "missing {key}");
            let mut corrupt = original.clone();
            corrupt.staged_rows.insert(key.clone(), vec![42]);
            assert!(plan(&corrupt, &opts).is_err(), "corrupt {key}");
        }
        let mut extra = original.clone();
        let unbound = Uuid::from_u128(999999).to_string();
        extra
            .staged_rows
            .insert(unbound, extra.staged_rows[&form].clone());
        regenerate_versions(&mut extra);
        assert!(plan(&extra, &opts).is_err());
        let doc = descriptor_names(&original, "Document").remove(0);
        let doc_form = Uuid::from_u128(900001).to_string();
        let mut shared = original.clone();
        shared.staged_rows.insert(
            doc.clone(),
            deflate(
                &String::from_utf8(inflate(&shared.staged_rows[&doc]).unwrap())
                    .unwrap()
                    .replace(&doc_form, &form)
                    .into_bytes(),
            )
            .unwrap(),
        );
        assert!(
            format!("{:#}", plan(&shared, &opts).unwrap_err())
                .contains("more than one metadata owner")
        );
        let mut unknown = original.clone();
        let mut text = String::from_utf8(inflate(&unknown.staged_rows[&form]).unwrap()).unwrap();
        text = text.replacen("{1,", "{999,", 1);
        unknown
            .staged_rows
            .insert(form.clone(), deflate(text.as_bytes()).unwrap());
        let err = format!("{:#}", plan(&unknown, &opts).unwrap_err());
        assert!(err.contains("not a descriptor row"), "{err}");
        // The exporter can project a valid descriptor even if the stored
        // tail carries unrepresented data. Closed reconstruction must not.
        let mut surplus = original.clone();
        let mut tree = ibcmd_restructure::brace::parse_row_strict(
            &inflate(&original.staged_rows[&form]).unwrap(),
        )
        .unwrap();
        let ibcmd_restructure::brace::Brace::List(fields) = &mut tree else {
            panic!("form record")
        };
        *fields.last_mut().unwrap() = ibcmd_restructure::brace::Brace::num(27);
        surplus.staged_rows.insert(
            form.clone(),
            deflate(&ibcmd_restructure::brace::serialize_row(&tree)).unwrap(),
        );
        let err = format!("{:#}", plan(&surplus, &opts).unwrap_err());
        assert!(
            err.contains("unrepresented owned Form field or layout"),
            "{err}"
        );
        let id = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
            &original.staged_rows["root"],
        )
        .unwrap();
        let root_tree = ibcmd_restructure::brace::parse_row_strict(
            &inflate(&original.staged_rows[&id]).unwrap(),
        )
        .unwrap();
        let groups = root::export::configuration_section_ids(&root_tree).unwrap();
        assert!(groups.len() > 1);
        for group in groups {
            let mut group_alias = original.clone();
            let catalog = descriptor_names(&group_alias, "Catalog").remove(0);
            group_alias.staged_rows.insert(
                catalog.clone(),
                deflate(
                    &String::from_utf8(inflate(&group_alias.staged_rows[&catalog]).unwrap())
                        .unwrap()
                        .replace(&form, &group)
                        .into_bytes(),
                )
                .unwrap(),
            );
            let descriptor = String::from_utf8(
                inflate(&group_alias.staged_rows.remove(&form).unwrap()).unwrap(),
            )
            .unwrap()
            .replace(&form, &group);
            group_alias
                .staged_rows
                .insert(group.clone(), deflate(descriptor.as_bytes()).unwrap());
            let body_bytes = group_alias.staged_rows.remove(&body).unwrap();
            group_alias
                .staged_rows
                .insert(format!("{group}.0"), body_bytes);
            regenerate_versions(&mut group_alias);
            assert!(
                format!("{:#}", plan(&group_alias, &opts).unwrap_err())
                    .contains("more than one metadata owner")
            );
        }
    }
}

#[test]
fn owned_and_owner_descriptors_reject_missing_separators_and_trailing_data() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = owned_input(profile, false);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for key in [
            descriptor_names(&original, "Catalog").remove(0),
            Uuid::from_u128(900000).to_string(),
        ] {
            let text = String::from_utf8(inflate(&original.staged_rows[&key]).unwrap()).unwrap();
            let variants = [
                ("missing-structured-comma", text.replacen("},\"", "}\"", 1)),
                ("missing-comma", text.replacen("{1,", "{1 ", 1)),
                ("empty-field", text.replacen("{1,", "{1,,", 1)),
                ("trailing-token", format!("{text} 999")),
                ("trailing-record", format!("{text} {{999}}")),
            ];
            for (label, plain) in variants {
                assert_ne!(plain, text);
                let mut bad = original.clone();
                bad.staged_rows
                    .insert(key.clone(), deflate(plain.as_bytes()).unwrap());
                if plan(&bad, &opts).is_ok() {
                    accepted.push(format!("{profile:?}:{key}:{label}"));
                }
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "lexically corrupt descriptors were accepted: {accepted:?}"
    );
}

#[test]
fn owned_form_help_flag_does_not_create_an_unreferenced_role_entry() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = owned_input(profile, true);
        for kind in ["Catalog", "Document"] {
            set_owned_form_roles(&mut input, kind, &[]);
        }
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let registry = inflate(
            &result
                .params
                .iter()
                .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let parsed = ibcmd_restructure_engine::si::parse(&registry).unwrap();
        let properties =
            ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::parse(
                &inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == ibcmd_restructure::service_cache::rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
        for id in [900000, 900001] {
            let uuid = Uuid::from_u128(id).to_string();
            let record = parsed.records.iter().find(|r| r.uuid == uuid).unwrap();
            assert!(registry[record.start..record.end].ends_with(b",1,0"));
            assert!(!properties.entries.iter().any(|entry| entry.key == uuid));
        }
    }
}

fn replace_form_record(
    input: &mut BootstrapInput,
    edit: impl FnOnce(&mut Vec<ibcmd_restructure::brace::Brace>),
) {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    let id = Uuid::from_u128(900000).to_string();
    let mut tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
    let Brace::List(root) = &mut tree else {
        unreachable!()
    };
    let Brace::List(wrapper) = &mut root[1] else {
        unreachable!()
    };
    let Brace::List(fields) = &mut wrapper[1] else {
        unreachable!()
    };
    edit(fields);
    input
        .staged_rows
        .insert(id, deflate(&serialize_row(&tree)).unwrap());
}

#[test]
fn negative_form_purpose_count_returns_an_error() {
    use ibcmd_restructure::brace::Brace;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut source = owned_input(profile, false);
        replace_form_record(&mut source, |record| {
            record[4] = Brace::List(vec![Brace::num(-1)])
        });
        let err = plan(
            &source,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .expect_err("negative purposes count");
        assert!(
            format!("{err:#}").contains("invalid use purposes count"),
            "{err:#}"
        );
    }
}

#[test]
fn multiline_owned_synonym_preserves_native_text() {
    use ibcmd_restructure::{brace::Brace, service_cache::rows};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut source = owned_input(profile, false);
        replace_form_record(&mut source, |record| {
            let Brace::List(header) = &mut record[1] else {
                unreachable!()
            };
            header[3] = Brace::List(vec![
                Brace::num(1),
                Brace::str("ru"),
                Brace::str("First\r\nSecond \"quoted\""),
            ]);
        });
        let output = plan(
            &source,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let reg = inflate(
            &output
                .params
                .iter()
                .find(|r| r.name == rows::REGISTRY)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let parsed = ibcmd_restructure_engine::si::parse(&reg).unwrap();
        let form = &parsed.records[parsed
            .index_of(&Uuid::from_u128(900000).to_string())
            .unwrap()];
        let actual = std::str::from_utf8(&reg[form.synonyms.0..form.synonyms.1]).unwrap();
        assert_eq!(
            actual,
            "{1,1,\r\n{\"ru\",\"First\r\nSecond \"\"quoted\"\"\"}\r\n}"
        );
    }
}

#[test]
fn role_keys_follow_command_groups_in_the_service_map() {
    use ibcmd_restructure::service_cache::rows;
    use ibcmd_restructure_engine::restructure::caches::{
        help_props::HelpProps, order::iteration_order, root::kind_of_class,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = source_with_additions(
            profile,
            false,
            Some(1),
            true,
            Some(MemberSource {
                line_length: 9,
                full_types: false,
            }),
            SourceAdditions {
                owned_forms: Some(false),
                commands: Some(commands::Case::Groups),
                ..Default::default()
            },
        )
        .0;
        let output = plan(
            &source,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let cache = |name: &str| {
            inflate(&output.params.iter().find(|r| r.name == name).unwrap().bytes).unwrap()
        };
        let parsed = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
        let mut keys = Vec::new();
        for kind in ["Catalog", "Document", "CommandGroup"] {
            keys.extend(
                parsed
                    .records
                    .iter()
                    .filter(|r| kind_of_class(&parsed.classes[r.kind]) == Some(kind))
                    .map(|r| r.uuid.clone()),
            );
        }
        assert_eq!(keys.len(), 8);
        keys.extend([
            Uuid::from_u128(900000).to_string(),
            Uuid::from_u128(900001).to_string(),
            ibcmd_restructure::brace::NIL_UUID.to_owned(),
        ]);
        let props = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
        let expected = iteration_order(keys.iter().map(String::as_str)).unwrap();
        assert_eq!(
            props
                .entries
                .iter()
                .map(|r| r.key.as_str())
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn owned_form_stored_names_survive_registration_without_path_normalization() {
    use ibcmd_restructure::{brace::Brace, service_cache::rows};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = owned_input(profile, false);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let renamed = |name: &str| {
            let mut input = source.clone();
            replace_form_record(&mut input, |record| {
                let Brace::List(header) = &mut record[1] else {
                    unreachable!()
                };
                assert_eq!(header[2], Brace::str("OwnedManaged"));
                header[2] = Brace::str(name);
            });
            input
        };
        for name in ["..", "COM1", "a/b", r"a\b", "bad:drive", "bad.", "bad "] {
            assert!(plan(&renamed(name), &opts).is_err(), "{name}");
        }
        for name in [
            "CovOwnedScalarLabelFieldTextColor_#162779",
            "CovOwnedScalarUsualGroupTitleTextColor_#333333",
        ] {
            let result = plan(&renamed(name), &opts).expect("stored form name is a path segment");
            let raw = inflate(
                &result
                    .params
                    .iter()
                    .find(|r| r.name == rows::REGISTRY)
                    .unwrap()
                    .bytes,
            )
            .unwrap();
            let registry = ibcmd_restructure_engine::si::parse(&raw).unwrap();
            let form = &registry.records[registry
                .index_of(&Uuid::from_u128(900000).to_string())
                .unwrap()];
            assert_eq!(form.name, name);
            assert_eq!(form.parent, descriptor_names(&source, "Catalog")[0]);
        }
    }
}

pub(super) fn legacy_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let native = business_task::public(profile)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("corpus-legacy-compat81-configuration/native");
    *configuration=String::from_utf8(configuration.clone()).unwrap()
        .replace("</ChildObjects>", "<Interface>CovLegacyInterface</Interface><Catalog>CovLegacyCatalog</Catalog></ChildObjects>").into_bytes();
    for path in [
        "Catalogs/CovLegacyCatalog.xml",
        "Catalogs/CovLegacyCatalog/Forms/CovOrdinaryForm.xml",
        "Interfaces/CovLegacyInterface.xml",
    ] {
        files.push((
            source.join(path),
            Arc::new(std::fs::read(native.join(path)).unwrap()),
        ));
    }
}

#[test]
fn legacy_ordinary_form_is_a_descriptor_only_catalog_child() {
    use ibcmd_restructure::service_cache::rows;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let stage = |compatibility_override| {
            source_with_additions(
                profile,
                false,
                None,
                false,
                None,
                SourceAdditions {
                    legacy_catalog: true,
                    compatibility_override,
                    ..Default::default()
                },
            )
            .0
        };
        let mut input = stage(Some("Version8_1"));
        let plan_ok = plan(&input, &options).unwrap();
        // Frozen compat81-mixed-case.1CD.gz stores the Boolean marker,
        // a variable 9-character code and a 25-character description.
        use ibcmd_restructure::schema::{SqlType, TableView};
        let [table] = plan_ok.created_tables.as_slice() else {
            panic!("one legacy Catalog expected")
        };
        assert_eq!(
            table
                .columns
                .iter()
                .map(|c| (c.name.as_str(), c.sql_type.clone()))
                .collect::<Vec<_>>(),
            [
                ("_IDRRef", SqlType::Reference),
                ("_Version", SqlType::Timestamp),
                ("_Marked", SqlType::Boolean),
                ("_IsMetadata", SqlType::Boolean),
                ("_Code", SqlType::NVarChar(9)),
                ("_Description", SqlType::NVarChar(25)),
            ]
        );
        let [entry] = plan_ok.schema.tables() else {
            panic!("one schema entry expected")
        };
        let indexes = TableView::new(entry).unwrap().indexes().unwrap();
        assert_eq!(
            indexes.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["Code", "Descr"]
        );
        let registry = ibcmd_restructure_engine::si::parse(
            &inflate(
                &plan_ok
                    .params
                    .iter()
                    .find(|r| r.name == rows::REGISTRY)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        let owner = descriptor_names(&input, "Catalog").remove(0);
        let mut children = registry
            .records
            .iter()
            .filter(|record| record.parent == owner);
        let form = children.next().unwrap();
        assert_eq!(form.name, "CovOrdinaryForm");
        assert!(children.next().is_none());
        let body = format!("{}.0", form.uuid);
        assert!(!plan_ok.asset_rows.contains(&body));
        input.staged_rows.insert(body, deflate(b"{}").unwrap());
        regenerate_versions(&mut input);
        let Err(error) = plan(&input, &options) else {
            panic!("unmeasured ordinary body")
        };
        assert!(
            format!("{error:#}").contains("ordinary Form body"),
            "{error:#}"
        );
        assert!(
            plan(&stage(None), &options).is_err(),
            "modern owner accepted ordinary Form"
        );
    }
}
