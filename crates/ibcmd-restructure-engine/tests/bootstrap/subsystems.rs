use super::*;
use ibcmd_restructure::service_cache::{CACHE_C40AAFD6, rows};
use ibcmd_restructure_engine::restructure::caches::{help_props::HelpProps, synonyms::Synonyms};

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    composition: bool,
    multiline: Option<bool>,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/Subsystems"
    ));
    for name in [
        "CovTemplate",
        "CovRightsTree",
        "CovUseOneCommand_true",
        "CovIncludeHelpInContents_false",
        "CovIncludeInCommandInterface_false",
        "CovExplanation_Cov",
        "CovSubsystemContentTemplate",
    ] {
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<Subsystem>{name}</Subsystem></ChildObjects>"),
            )
            .into_bytes();
        let xml = std::fs::read_to_string(public.join(format!("{name}.xml")))
            .unwrap()
            .replace("Catalog.CovReferencedCatalog", "Catalog.CovTemplate");
        files.push((
            source.join(format!("Subsystems/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    for name in ["CovChildA", "CovChildB"] {
        let path = format!("CovRightsTree/Subsystems/{name}.xml");
        files.push((
            source.join("Subsystems").join(&path),
            Arc::new(std::fs::read(public.join(path)).unwrap()),
        ));
    }
    if composition {
        for (path, content) in files
            .iter_mut()
            .filter(|(path, _)| path.starts_with(source.join("Subsystems")))
        {
            let name = path.file_stem().unwrap().to_str().unwrap();
            if [
                "CovTemplate",
                "CovChildA",
                "CovChildB",
                "CovIncludeHelpInContents_false",
            ]
            .contains(&name)
            {
                let members = if ["CovTemplate", "CovChildB"].contains(&name) {
                    ["Catalog.CovTemplate", "Document.CovTemplate"]
                } else {
                    ["Document.CovTemplate", "Catalog.CovTemplate"]
                };
                let content_xml = members
                    .iter()
                    .map(|member| {
                        format!("<xr:Item xsi:type=\"xr:MDObjectRef\">{member}</xr:Item>")
                    })
                    .collect::<String>();
                let xml = String::from_utf8((**content).clone())
                    .unwrap()
                    .replace("<Content/>", &format!("<Content>{content_xml}</Content>"));
                *content = Arc::new(
                    xml.replace(
                        "<UseOneCommand>false</UseOneCommand>",
                        "<UseOneCommand>true</UseOneCommand>",
                    )
                    .into_bytes(),
                );
            }
        }
    }
    if let Some(crlf) = multiline {
        let eol = if crlf { "\r\n" } else { "\n" };
        for (_, data) in files.iter_mut().filter(|(path, _)| {
            path == &source.join("Subsystems/CovTemplate.xml")
                || path == &source.join("Subsystems/CovRightsTree/Subsystems/CovChildA.xml")
        }) {
            let xml = String::from_utf8((**data).clone()).unwrap().replace("<Explanation/>", &format!("<Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Line one{eol}Line two &#13;{eol}Line three &amp; &quot;quote&quot;</v8:content></v8:item></Explanation>"))
                .replace("<Synonym/>", &format!("<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Synonym one{eol}Synonym two &#13;{eol}Synonym three &amp; &quot;quote&quot;</v8:content></v8:item></Synonym>"));
            *data = Arc::new(xml.into_bytes());
        }
    }
}

#[test]
fn localized_subsystem_values_keep_native_line_breaks_and_quotes() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for crlf in [false, true] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    subsystems: true,
                    subsystem_multiline: Some(crlf),
                    ..Default::default()
                },
            );
            let plan = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let cache = |key: &str| {
                String::from_utf8(
                    inflate(
                        &plan
                            .params
                            .iter()
                            .find(|row| row.name == key)
                            .unwrap()
                            .bytes,
                    )
                    .unwrap(),
                )
                .unwrap()
            };
            let stored_eol = if crlf { "\r\r\n" } else { "\r\n" };
            for (key, prefix) in [(rows::REGISTRY, "Synonym"), (rows::SYNONYMS, "Line")] {
                let payload = format!(
                    "{prefix} one{stored_eol}{prefix} two \r{stored_eol}{prefix} three & \"\"quote\"\""
                );
                let actual = cache(key);
                assert_eq!(
                    actual.matches(&payload).count(),
                    2,
                    "{profile:?} crlf={crlf}, cache={key}"
                );
            }
        }
    }
}

#[test]
fn composed_subsystem_members_and_command_flags_have_native_order() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                subsystems: true,
                subsystem_composition: true,
                ..Default::default()
            },
        );
        let plan = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let cache = inflate(
            &plan
                .params
                .iter()
                .find(|row| row.name == CACHE_C40AAFD6)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let (catalog, document) = if profile == BootstrapProfile::Platform83 {
            (
                "e2febc47-2d9f-5ec9-b443-4206d78615a7",
                "56bacdb0-f66e-5b95-8b34-fa7e99a32298",
            )
        } else {
            (
                "17af7d5b-d70f-5d41-b57b-9e0f4b0b05c4",
                "458143c4-ae00-5c66-bfca-6302004e5e56",
            )
        };
        let ids = [
            (
                "5d06fab7-e0b8-5156-8044-a1c0c31c74a3",
                vec![catalog, document],
            ),
            (
                "9e3eab7f-f748-5dd6-964c-9773fc9f2663",
                vec![document, catalog],
            ),
            ("2d2cd36e-8756-5e8b-89c5-15c68432d09d", vec![catalog]),
            (
                "fed4100e-2282-5d47-b3d5-02d7432b0630",
                vec![document, catalog],
            ),
            (
                "e1c08b19-8d26-5412-8fb3-af8f4ea45795",
                vec![catalog, document],
            ),
        ];
        let mut content = vec![Brace::num(5)];
        for (id, members) in ids {
            content.push(Brace::uuid(id));
            content.push(Brace::atom(members.len()));
            content.extend(members.into_iter().map(Brace::uuid));
        }
        let mut flags = vec![Brace::num(5)];
        flags.extend(
            [
                "0d70a90b-70a4-5ab7-b63c-35148d2ef7f5",
                "5d06fab7-e0b8-5156-8044-a1c0c31c74a3",
                "9e3eab7f-f748-5dd6-964c-9773fc9f2663",
                "e1c08b19-8d26-5412-8fb3-af8f4ea45795",
                "fed4100e-2282-5d47-b3d5-02d7432b0630",
            ]
            .into_iter()
            .map(Brace::uuid),
        );
        assert_eq!(
            parse_row_strict(&cache).unwrap(),
            Brace::List(vec![
                Brace::num(1),
                Brace::List(content),
                Brace::List(flags)
            ])
        );
    }
}

#[test]
fn subsystem_content_binds_to_real_registry_members_and_interface_assets() {
    use ibcmd_compiler_families::compiler::{
        bodies::command_interface::{CommandInterfaceModel, command_interface_plaintext},
        families::assets::{SourceAssetRegistry, SourceAssetRole},
    };
    use ibcmd_metadata_model::metadata_model::common::design_time_reference;
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    let subsystem = "9e3eab7f-f748-5dd6-964c-9773fc9f2663";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                subsystems: true,
                own_attributes: true,
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let member = Uuid::from_u128(1001).to_string();
        for (id, valid) in [
            (&member[..], true),
            ("12345678-9abc-4def-8123-456789abcdef", false),
            ("00000000-0000-0000-0000-000000000000", false),
        ] {
            let mut candidate = input.clone();
            let mut tree =
                parse_row_strict(&inflate(&candidate.staged_rows[subsystem]).unwrap()).unwrap();
            let Brace::List(root) = &mut tree else {
                unreachable!()
            };
            let Brace::List(payload) = &mut root[1] else {
                unreachable!()
            };
            payload[7] = Brace::List(vec![
                Brace::num(0),
                Brace::num(1),
                design_time_reference(id),
            ]);
            candidate
                .staged_rows
                .insert(subsystem.into(), deflate(&serialize_row(&tree)).unwrap());
            let result = plan(&candidate, &opts);
            if valid {
                let plan = result.unwrap();
                let cache = inflate(
                    &plan
                        .params
                        .iter()
                        .find(|row| row.name == CACHE_C40AAFD6)
                        .unwrap()
                        .bytes,
                )
                .unwrap();
                assert!(
                    std::str::from_utf8(&cache)
                        .unwrap()
                        .contains(&format!("{subsystem},1,{id}"))
                );
            } else {
                let error = format!("{:#}", result.unwrap_err());
                assert!(
                    error.contains("content has no registered metadata identity"),
                    "{error}"
                );
            }
        }
        let interface = command_interface_plaintext(&CommandInterfaceModel::default()).unwrap();
        let route = SourceAssetRegistry
            .route("Subsystem", SourceAssetRole::CommandInterface)
            .unwrap();
        let name = format!("{subsystem}{}", route.suffix());
        let stored = deflate(&interface).unwrap();
        let mut candidate = input.clone();
        candidate.staged_rows.insert(name.clone(), stored.clone());
        regenerate_versions(&mut candidate);
        let plan_ok = plan(&candidate, &opts).unwrap();
        assert!(plan_ok.asset_rows.contains(&name));
        assert_eq!(candidate.staged_rows[&name], stored);
        for invalid in [b"{999}".to_vec(), [interface.as_slice(), b"{0}"].concat()] {
            candidate
                .staged_rows
                .insert(name.clone(), deflate(&invalid).unwrap());
            assert!(plan(&candidate, &opts).is_err());
        }
        let mut unknown = input;
        unknown
            .staged_rows
            .insert(format!("{subsystem}.99"), stored);
        regenerate_versions(&mut unknown);
        assert!(
            format!("{:#}", plan(&unknown, &opts).unwrap_err())
                .contains("unmeasured auxiliary asset")
        );
    }
}

#[test]
fn nested_subsystems_publish_the_complete_descriptor_tree() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                subsystems: true,
                command_group_cohort: Some(false),
                ..Default::default()
            },
        );
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .expect("initial nested subsystem descriptors must be reconstructed in their own scope");
        let cache = |key: &str| {
            inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == key)
                    .unwrap()
                    .bytes,
            )
            .unwrap()
        };
        let content = cache(CACHE_C40AAFD6);
        let catalog = if profile == BootstrapProfile::Platform83 {
            "e2febc47-2d9f-5ec9-b443-4206d78615a7"
        } else {
            "17af7d5b-d70f-5d41-b57b-9e0f4b0b05c4"
        };
        let target = format!(
            "{{1,\r\n{{1,2d2cd36e-8756-5e8b-89c5-15c68432d09d,1,{catalog}}},\r\n{{1,0d70a90b-70a4-5ab7-b63c-35148d2ef7f5}}\r\n}}"
        );
        assert_eq!(
            ibcmd_restructure::brace::parse_row_strict(&content).unwrap(),
            ibcmd_restructure::brace::parse_row_strict(target.as_bytes()).unwrap()
        );
        let root = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
            &input.staged_rows["root"],
        )
        .unwrap();
        let parent = "d585149c-6ae8-5b2f-97fa-260af15677f3";
        let expected = [
            (
                "9e3eab7f-f748-5dd6-964c-9773fc9f2663",
                root.as_str(),
                "CovTemplate",
                (1, 1),
            ),
            (parent, root.as_str(), "CovRightsTree", (1, 1)),
            (
                "5d06fab7-e0b8-5156-8044-a1c0c31c74a3",
                parent,
                "CovChildA",
                (1, 1),
            ),
            (
                "fed4100e-2282-5d47-b3d5-02d7432b0630",
                parent,
                "CovChildB",
                (1, 1),
            ),
            (
                "0d70a90b-70a4-5ab7-b63c-35148d2ef7f5",
                root.as_str(),
                "CovUseOneCommand_true",
                (1, 1),
            ),
            (
                "e1c08b19-8d26-5412-8fb3-af8f4ea45795",
                root.as_str(),
                "CovIncludeHelpInContents_false",
                (0, 1),
            ),
            (
                "1c510937-a126-56ac-811b-c56e0382a66a",
                root.as_str(),
                "CovIncludeInCommandInterface_false",
                (1, 0),
            ),
            (
                "9fad7189-6d9c-5f3e-8c45-a84e297ccb87",
                root.as_str(),
                "CovExplanation_Cov",
                (1, 1),
            ),
            (
                "2d2cd36e-8756-5e8b-89c5-15c68432d09d",
                root.as_str(),
                "CovSubsystemContentTemplate",
                (1, 1),
            ),
        ];
        let registry_bytes = cache(rows::REGISTRY);
        let registry = ibcmd_restructure_engine::si::parse(&registry_bytes).unwrap();
        let kind = registry
            .classes
            .iter()
            .position(|class| class == "37f2fa9a-b276-11d4-9435-004095e12fc7")
            .unwrap();
        let records = registry
            .records
            .iter()
            .filter(|record| record.kind == kind)
            .collect::<Vec<_>>();
        assert_eq!(records.len(), expected.len());
        for (actual, &(id, owner, name, flags)) in records.iter().zip(&expected) {
            let expected = ibcmd_restructure_engine::si::NewRecord {
                uuid: id.into(),
                parent: owner.into(),
                kind,
                name: name.into(),
                synonyms: Vec::new(),
                flags,
            }
            .render("\r\n");
            assert_eq!(
                &registry_bytes[actual.start..actual.end],
                expected.as_bytes()
            );
        }
        let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
        let picture = ibcmd_restructure::brace::parse_row_strict(
            br##"{"#",e6f51714-91cb-4dce-94fe-90ae3e3e1ad1,{4,0,{0},"",-1,-1,1,0,""}}"##,
        )
        .unwrap();
        for &(id, _, _, _) in &expected {
            let actual = help.entries.iter().find(|entry| entry.key == id).unwrap();
            assert_eq!(actual.props, vec![("12".to_owned(), picture.clone())]);
        }
        let mut insertion = ["Catalog", "Document"]
            .into_iter()
            .flat_map(|kind| descriptor_names(&input, kind))
            .collect::<Vec<_>>();
        insertion.extend(expected.iter().map(|(id, _, _, _)| id.to_string()));
        insertion.extend(descriptor_names(&input, "CommandGroup"));
        insertion.push(Uuid::nil().to_string());
        let order = ibcmd_restructure_engine::restructure::caches::order::iteration_order(
            insertion.iter().map(String::as_str),
        )
        .unwrap();
        assert_eq!(
            help.entries
                .iter()
                .map(|entry| entry.key.as_str())
                .collect::<Vec<_>>(),
            order
        );
        let synonyms = Synonyms::parse(&cache(rows::SYNONYMS)).unwrap();
        assert_eq!(
            synonyms.sections[7].entries,
            vec![(
                "9fad7189-6d9c-5f3e-8c45-a84e297ccb87".to_owned(),
                Synonyms::value(&[("ru".to_owned(), "Cov".to_owned())])
            )]
        );

        // Graph failures are diagnosed before any service publication plan.
        let mut missing = input.clone();
        missing
            .staged_rows
            .remove("5d06fab7-e0b8-5156-8044-a1c0c31c74a3");
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        assert!(
            format!("{:#}", plan(&missing, &opts).unwrap_err())
                .contains("missing subsystem descriptor")
        );
        let parent = "d585149c-6ae8-5b2f-97fa-260af15677f3";
        let mut duplicate = input.clone();
        let original = String::from_utf8(inflate(&duplicate.staged_rows[parent]).unwrap()).unwrap();
        let changed = original.replace(
            "fed4100e-2282-5d47-b3d5-02d7432b0630",
            "5d06fab7-e0b8-5156-8044-a1c0c31c74a3",
        );
        assert_ne!(original, changed);
        duplicate
            .staged_rows
            .insert(parent.to_owned(), deflate(changed.as_bytes()).unwrap());
        let err = format!("{:#}", plan(&duplicate, &opts).unwrap_err());
        assert!(err.contains("multiple owners or a cycle"), "{err}");
    }
}
