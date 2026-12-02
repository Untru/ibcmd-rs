use super::*;
use ibcmd_restructure::service_cache::{CACHE_C40AAFD6, rows};
use ibcmd_restructure_engine::restructure::caches::{help_props::HelpProps, synonyms::Synonyms};

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    composition: bool,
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
        let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
        for id in [
            "5d06fab7-e0b8-5156-8044-a1c0c31c74a3",
            "fed4100e-2282-5d47-b3d5-02d7432b0630",
            "d585149c-6ae8-5b2f-97fa-260af15677f3",
        ] {
            assert_eq!(
                help.entries
                    .iter()
                    .find(|entry| entry.key == id)
                    .unwrap()
                    .props[0]
                    .0,
                "12"
            );
        }
        let synonyms = Synonyms::parse(&cache(rows::SYNONYMS)).unwrap();
        assert_eq!(synonyms.sections[7].entries.len(), 1);
        assert_eq!(
            synonyms.sections[7].entries[0].0,
            "9fad7189-6d9c-5f3e-8c45-a84e297ccb87"
        );
        let registry = String::from_utf8(cache(rows::REGISTRY)).unwrap();
        assert!(
            registry.contains(
                "5d06fab7-e0b8-5156-8044-a1c0c31c74a3,d585149c-6ae8-5b2f-97fa-260af15677f3"
            )
        );
        assert!(
            registry.contains(
                "fed4100e-2282-5d47-b3d5-02d7432b0630,d585149c-6ae8-5b2f-97fa-260af15677f3"
            )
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
