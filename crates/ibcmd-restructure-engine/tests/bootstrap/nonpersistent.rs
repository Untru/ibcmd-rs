use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps, names_tables::NamesTables, synonyms::Synonyms, type_index::TypeIndex,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    Standalone,
    Members,
    DefinedMembers,
    Forms,
    DefaultForm,
    Roles,
    ConflictingRoles,
    FormPresentation,
    MainSchema,
    Modules,
    Composition,
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let (platform, version) = match profile {
        BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20"),
        BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21"),
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    for (offset, kind, folder) in [
        (0u128, "Report", "Reports"),
        (0x1000, "DataProcessor", "DataProcessors"),
    ] {
        let name = "CovTemplate";
        let mut xml =
            std::fs::read_to_string(public.join(folder).join(format!("{name}.xml"))).unwrap();
        if matches!(mode, Mode::Members | Mode::DefinedMembers) {
            let mut attribute = attribute_xml(
                &Uuid::from_u128(0x94_0000 + offset).to_string(),
                "OwnText",
                false,
            );
            let mut section = section_xml("Documents", name, 0x94_0100 + offset, 5, false)
                .replace("DocumentTabularSection", &format!("{kind}TabularSection"));
            if mode == Mode::DefinedMembers {
                let string = "<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>";
                let alias = "<Type><v8:TypeSet>cfg:DefinedType.CovResourceType</v8:TypeSet></Type>";
                attribute = attribute.replace(string, alias);
                section = section.replace(string, alias);
                if kind == "Report" {
                    let definition =
                        std::fs::read(public.join("DefinedTypes/CovResourceType.xml")).unwrap();
                    files.push((
                        source.join("DefinedTypes/CovResourceType.xml"),
                        Arc::new(definition),
                    ));
                    *configuration = String::from_utf8(configuration.clone())
                        .unwrap()
                        .replace(
                            "</ChildObjects>",
                            "<DefinedType>CovResourceType</DefinedType></ChildObjects>",
                        )
                        .into_bytes();
                }
            }
            xml = xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{attribute}{section}</ChildObjects>"),
            );
        }
        if matches!(
            mode,
            Mode::Forms
                | Mode::DefaultForm
                | Mode::FormPresentation
                | Mode::Roles
                | Mode::ConflictingRoles
        ) {
            let template=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain/Catalogs/CorpusList/Forms/ListForm.xml");
            let mut form = std::fs::read_to_string(template)
                .unwrap()
                .replace(
                    "c099c30b-8a08-45b0-be7d-9594366e78a5",
                    &Uuid::from_u128(0x94_0200 + offset).to_string(),
                )
                .replace("version=\"2.20\"", &format!("version=\"{version}\""));
            if mode == Mode::FormPresentation {
                form = form.replace("<v8:content>ListForm</v8:content>","<v8:content>Form header one\nheader two</v8:content>")
                    .replace("</Properties>", "<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Form title one\ntitle two</v8:content></v8:item></ExtendedPresentation></Properties>");
                xml=xml.replace("<ExtendedPresentation/>","<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Owner title one\nowner title two</v8:content></v8:item></ExtendedPresentation>");
            }
            xml = xml.replace(
                "<ChildObjects/>",
                "<ChildObjects><Form>ListForm</Form></ChildObjects>",
            );
            if mode == Mode::DefaultForm {
                xml = xml.replace(
                    "<DefaultForm/>",
                    &format!("<DefaultForm>{kind}.{name}.Form.ListForm</DefaultForm>"),
                );
            }
            if matches!(mode, Mode::Roles | Mode::ConflictingRoles) {
                let mut roles = vec!["DefaultForm", "AuxiliaryForm"];
                if kind == "Report" {
                    roles.extend([
                        "DefaultSettingsForm",
                        "AuxiliarySettingsForm",
                        "DefaultVariantForm",
                    ]);
                    if profile == BootstrapProfile::Platform85 {
                        roles.push("AuxiliaryVariantForm");
                    }
                }
                for (index, role) in roles.into_iter().enumerate() {
                    let mut form_name = "ListForm".to_owned();
                    if mode == Mode::Roles && index > 0 {
                        form_name = format!("BoundRole{index}");
                        let clone = form
                            .replace(
                                &Uuid::from_u128(0x94_0200 + offset).to_string(),
                                &Uuid::from_u128(0x94_0200 + offset + index as u128).to_string(),
                            )
                            .replace(
                                "<Name>ListForm</Name>",
                                &format!("<Name>{form_name}</Name>"),
                            );
                        files.push((
                            source.join(format!("{folder}/{name}/Forms/{form_name}.xml")),
                            Arc::new(clone.into_bytes()),
                        ));
                        xml = xml.replace(
                            "</ChildObjects>",
                            &format!("<Form>{form_name}</Form></ChildObjects>"),
                        );
                    }
                    xml = xml.replace(
                        &format!("<{role}/>"),
                        &format!("<{role}>{kind}.{name}.Form.{form_name}</{role}>"),
                    );
                }
            }
            files.push((
                source.join(format!("{folder}/{name}/Forms/ListForm.xml")),
                Arc::new(form.into_bytes()),
            ));
        }
        if mode == Mode::MainSchema && kind == "Report" {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain/Reports/FilterProbeReport/Templates/MainSchema.xml");
            let template = std::fs::read_to_string(path)
                .unwrap()
                .replace("version=\"2.20\"", &format!("version=\"{version}\""))
                .replace(
                    "<v8:content>MainSchema</v8:content>",
                    "<v8:content>Template header one\nheader two</v8:content>",
                );
            xml = xml.replace("<ChildObjects/>","<ChildObjects><Template>MainSchema</Template></ChildObjects>")
                .replace("<MainDataCompositionSchema/>","<MainDataCompositionSchema>Report.CovTemplate.Template.MainSchema</MainDataCompositionSchema>");
            files.push((
                source.join("Reports/CovTemplate/Templates/MainSchema.xml"),
                Arc::new(template.into_bytes()),
            ));
        }
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<{kind}>{name}</{kind}></ChildObjects>"),
            )
            .into_bytes();
        files.push((
            source.join(format!("{folder}/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
}

#[test]
fn nonpersistent_combined_presentations_follow_each_owner_and_preserve_stored_text() {
    use ibcmd_restructure_engine::restructure::caches::order::iteration_order;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let form_input = input(profile, Mode::FormPresentation);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let result = plan(&form_input, &opts).unwrap();
        let cache = |key: &str| {
            inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
        };
        let form_ids = [
            Uuid::from_u128(0x94_0200).to_string(),
            Uuid::from_u128(0x94_1200).to_string(),
        ];
        let report = descriptor_names(&form_input, "Report").pop().unwrap();
        let processor = descriptor_names(&form_input, "DataProcessor")
            .pop()
            .unwrap();
        let expected = iteration_order([
            report.as_str(),
            form_ids[0].as_str(),
            processor.as_str(),
            form_ids[1].as_str(),
        ])
        .unwrap();
        let synonyms = Synonyms::parse(&cache(rows::SYNONYMS)).unwrap();
        let actual = synonyms.sections[0]
            .entries
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
        let registry = String::from_utf8(cache(rows::REGISTRY)).unwrap();
        let presentations = String::from_utf8(cache(rows::SYNONYMS)).unwrap();
        assert_eq!(registry.matches("Form header one\r\nheader two").count(), 2);
        assert_eq!(
            presentations.matches("Form title one\r\ntitle two").count(),
            2
        );
        let template = input(profile, Mode::MainSchema);
        let result = plan(&template, &opts).unwrap();
        let registry = String::from_utf8(
            inflate(
                &result
                    .params
                    .iter()
                    .find(|r| r.name == rows::REGISTRY)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(registry.contains("Template header one\r\nheader two"));
    }
}

#[test]
fn initial_registers_precede_sequences_in_composed_physical_and_xdto_state() {
    use ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                registry_cohort: Some(false),
                nonpersistent: Some(Mode::Plain),
                sequences: Some(sequences::Mode::Plain),
                document_journals: Some(document_journals::Mode::Plain),
                information_registers: Some(information_registers::Mode::Plain),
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
        .unwrap();
        let reg = descriptor_names(&input, "InformationRegister")
            .pop()
            .unwrap();
        let seq = descriptor_names(&input, "Sequence").pop().unwrap();
        assert!(
            result.names.number_of(&reg, "InfoRg").unwrap()
                < result.names.number_of(&seq, "Seq").unwrap()
        );
        let get = |key: &str| result.params.iter().find(|r| r.name == key).unwrap();
        let names = NamesTables::parse(&inflate(&get(rows::NAMES_TABLES).bytes).unwrap()).unwrap();
        assert!(
            names.entries.iter().position(|r| r.object == reg).unwrap()
                < names.entries.iter().position(|r| r.object == seq).unwrap()
        );
        let xml = XdtoModel::from_stored(&get(rows::XDTO).bytes).unwrap().xml;
        assert!(
            xml.find("InformationRegisterRecord.CovTemplate").unwrap()
                < xml.find("SequenceRecord.CovTemplate").unwrap()
        );
    }
}

#[test]
fn nonpersistent_form_roles_preserve_native_codes_and_priority() {
    use ibcmd_restructure::brace::Brace;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::Roles, Mode::ConflictingRoles] {
            let input = input(profile, mode);
            let result = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let cache = HelpProps::parse(
                &inflate(
                    &result
                        .params
                        .iter()
                        .find(|r| r.name == rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            for (offset, kind) in [(0u128, "Report"), (0x1000, "DataProcessor")] {
                let roles = if mode == Mode::ConflictingRoles {
                    vec![8]
                } else if kind == "Report" {
                    vec![8, 8, 9, 9, 12]
                } else {
                    vec![8, 8]
                };
                for (index, role) in roles.into_iter().enumerate() {
                    let id = Uuid::from_u128(0x94_0200 + offset + index as u128).to_string();
                    let entry = cache.entries.iter().find(|entry| entry.key == id).unwrap();
                    assert_eq!(
                        entry.props[1].1,
                        Brace::List(vec![Brace::str("N"), Brace::num(role)])
                    );
                }
                if mode == Mode::Roles
                    && kind == "Report"
                    && profile == BootstrapProfile::Platform85
                {
                    let id = Uuid::from_u128(0x94_0205 + offset).to_string();
                    assert!(cache.entries.iter().all(|entry| entry.key != id));
                }
            }
        }
    }
}

#[test]
fn nonpersistent_main_schema_requires_bound_valid_owned_template() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = input(profile, Mode::MainSchema);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let body = "952a4216-9b06-42b0-b0c4-2f3a13aa00d7.0";
        input.staged_rows.insert(
            body.to_owned(),
            deflate(b"not a composition template").unwrap(),
        );
        regenerate_versions(&mut input);
        assert!(plan(&input, &opts).is_err());
        input.staged_rows.remove(body);
        regenerate_versions(&mut input);
        assert!(plan(&input, &opts).is_err());
    }
}

#[test]
fn existing_report_schema_projects_exact_registry_and_properties_both_directions() {
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingOwnedTemplatesInput, project_existing_owned_templates,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let plain = input(profile, Mode::Plain);
        let composed = input(profile, Mode::MainSchema);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let owner = descriptor_names(&plain, "Report").pop().unwrap();
        let template = "952a4216-9b06-42b0-b0c4-2f3a13aa00d7";
        let body = format!("{template}.0");
        let mut next = input(profile, Mode::Plain);
        for key in [&owner, &template.to_owned(), &body] {
            next.staged_rows
                .insert(key.clone(), composed.staged_rows[key].clone());
        }
        regenerate_versions(&mut next);
        let before = plan(&plain, &opts).unwrap();
        let after = plan(&next, &opts).unwrap();
        let cache = |p: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan,
                     name: &str| {
            p.params
                .iter()
                .find(|r| r.name == name)
                .unwrap()
                .bytes
                .clone()
        };
        let mut missing_body = input(profile, Mode::Plain);
        missing_body.staged_rows = next.staged_rows.clone();
        missing_body.staged_rows.remove(&body);
        regenerate_versions(&mut missing_body);
        assert!(
            project_existing_owned_templates(&ExistingOwnedTemplatesInput {
                before: &plain.staged_rows,
                effective: &missing_body.staged_rows,
                registry: &cache(&before, rows::REGISTRY),
                help_props: &cache(&before, rows::HELP_PROPS),
                profile,
            })
            .is_err()
        );
        assert!(
            project_existing_owned_templates(&ExistingOwnedTemplatesInput {
                before: &plain.staged_rows,
                effective: &next.staged_rows,
                registry: &cache(&before, rows::REGISTRY),
                help_props: &cache(&after, rows::HELP_PROPS),
                profile,
            })
            .is_err()
        );
        for (source, target, old, new) in [
            (&plain, &next, &before, &after),
            (&next, &plain, &after, &before),
        ] {
            let result = project_existing_owned_templates(&ExistingOwnedTemplatesInput {
                before: &source.staged_rows,
                effective: &target.staged_rows,
                registry: &cache(old, rows::REGISTRY),
                help_props: &cache(old, rows::HELP_PROPS),
                profile,
            })
            .unwrap_or_else(|err| panic!("{profile:?}: {err:#}"));
            assert_eq!(
                inflate(&result.registry.bytes).unwrap(),
                inflate(&cache(new, rows::REGISTRY)).unwrap()
            );
            assert_eq!(
                inflate(&result.help_props.bytes).unwrap(),
                inflate(&cache(new, rows::HELP_PROPS)).unwrap()
            );
            assert_eq!(result.owner_descriptors, BTreeSet::from([owner.clone()]));
            let delta = BTreeSet::from([template.to_owned(), body.clone()]);
            if source.staged_rows.contains_key(template) {
                assert_eq!(result.removed_rows, delta);
                assert!(result.added_rows.is_empty());
            } else {
                assert_eq!(result.added_rows, delta);
                assert!(result.removed_rows.is_empty());
            }
        }
    }
}

#[test]
fn nonpersistent_declared_type_uses_include_each_member_and_its_ancestors() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = input(profile, Mode::DefinedMembers);
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let row = result
            .params
            .iter()
            .find(|row| row.name == rows::HELP_PROPS)
            .unwrap();
        let cache = HelpProps::parse(&inflate(&row.bytes).unwrap()).unwrap();
        let property = |id: &str, key: &str| {
            let entry = cache.entries.iter().find(|entry| entry.key == id).unwrap();
            let value = &entry.props.iter().find(|(p, _)| p == key).unwrap().1;
            let parts = value.as_list().unwrap()[2].as_list().unwrap();
            let count = parts[1].as_atom().unwrap().parse::<usize>().unwrap();
            assert_eq!(parts.len(), count + 2);
            count
        };
        for (offset, kind) in [(0u128, "Report"), (0x1000, "DataProcessor")] {
            let owner = descriptor_names(&input, kind).pop().unwrap();
            assert_eq!(property(&owner, "24"), 2);
            for sub in [0x94_0000, 0x94_0100, 0x94_0105] {
                assert_eq!(
                    property(&Uuid::from_u128(sub + offset).to_string(), "24"),
                    1
                );
            }
        }
        let alias = descriptor_names(&input, "DefinedType").pop().unwrap();
        let tree = ibcmd_restructure::brace::parse_row_strict(
            &inflate(&input.staged_rows[&alias]).unwrap(),
        )
        .unwrap();
        let names =
            ibcmd_metadata_model::metadata_model::export::object_names("DefinedType", &tree)
                .unwrap();
        assert_eq!(property(&names.types[0].type_id, "23"), 10);
    }
}

fn input(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    let stand = mode == Mode::Standalone;
    let mut input = member_source_input(
        profile,
        false,
        (!stand).then_some(1),
        !stand,
        MemberSource {
            own_attributes: !stand,
            registry_cohort: (!stand).then_some(false),
            nonpersistent: Some(mode),
            sequences: (mode == Mode::Composition).then_some(sequences::Mode::Plain),
            document_journals: (mode == Mode::Composition)
                .then_some(document_journals::Mode::Plain),
            ..Default::default()
        },
    );
    if mode == Mode::Modules {
        let blob = ibcmd_module_blob::pack_module_blob_bytes_base_free(
            b"Procedure Probe() Export\r\nEndProcedure\r\n",
            None,
        )
        .unwrap()
        .blob;
        for kind in ["Report", "DataProcessor"] {
            let owner = descriptor_names(&input, kind).pop().unwrap();
            for suffix in [".0", ".2"] {
                input
                    .staged_rows
                    .insert(format!("{owner}{suffix}"), blob.clone());
            }
        }
        regenerate_versions(&mut input);
    }
    if mode == Mode::MainSchema {
        let body = common_resources::coverage_body(
            profile,
            "corpus-english-composition",
            "CovEnglishComposition",
        );
        input
            .staged_rows
            .insert("952a4216-9b06-42b0-b0c4-2f3a13aa00d7.0".to_owned(), body);
        regenerate_versions(&mut input);
    }
    input
}

#[test]
fn nonpersistent_families_publish_registry_generations_and_declared_assets() {
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for mode in [
            Mode::Plain,
            Mode::Standalone,
            Mode::Members,
            Mode::Forms,
            Mode::DefaultForm,
            Mode::FormPresentation,
            Mode::MainSchema,
            Mode::Modules,
            Mode::Composition,
        ] {
            let input = input(profile, mode);
            let result = match plan(&input, &options) {
                Ok(plan) => plan,
                Err(error) => {
                    refused.push(format!("{profile:?}/{mode:?}: {error:#}"));
                    continue;
                }
            };
            assert!(
                result.created_tables.iter().all(
                    |t| !t.name.starts_with("_Report") && !t.name.starts_with("_DataProcessor")
                )
            );
            let cache = |key: &str| {
                inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
            };
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            for (offset, kind) in [(0u128, "Report"), (0x1000, "DataProcessor")] {
                let owner = descriptor_names(&input, kind).pop().unwrap();
                assert!(registry.records.iter().any(|r| r.uuid == owner));
                assert!(names.entries.iter().all(|r| r.object != owner));
                let entry = index
                    .sections
                    .iter()
                    .flat_map(|s| &s.entries)
                    .find(|r| r.object == owner)
                    .unwrap();
                assert_eq!(
                    entry.types.iter().map(|s| s.index).collect::<Vec<_>>(),
                    [0, 1]
                );
                let entry = help.entries.iter().find(|r| r.key == owner).unwrap();
                assert_eq!(
                    entry
                        .props
                        .iter()
                        .map(|(key, _)| key.as_str())
                        .collect::<Vec<_>>(),
                    if kind == "Report" {
                        vec!["4", "11", "9"]
                    } else {
                        vec!["4", "11"]
                    }
                );
                if matches!(
                    mode,
                    Mode::Forms | Mode::DefaultForm | Mode::FormPresentation
                ) {
                    let form = Uuid::from_u128(0x94_0200 + offset).to_string();
                    assert!(
                        registry
                            .records
                            .iter()
                            .any(|r| r.uuid == form && r.parent == owner)
                    );
                    assert!(result.asset_rows.contains(&format!("{form}.0")));
                    if mode == Mode::DefaultForm {
                        assert!(format!("{:?}", entry.props[0].1).contains(&form));
                        assert!(
                            help.entries
                                .iter()
                                .any(|r| r.key == form && format!("{:?}", r.props).contains("8"))
                        );
                    }
                    if mode == Mode::FormPresentation {
                        let synonyms = Synonyms::parse(&cache(rows::SYNONYMS)).unwrap();
                        assert!(
                            synonyms.sections[0]
                                .entries
                                .iter()
                                .any(|(key, value)| key == &form
                                    && format!("{value:?}").contains("Form title"))
                        );
                    }
                }
                if mode == Mode::MainSchema && kind == "Report" {
                    let template = "952a4216-9b06-42b0-b0c4-2f3a13aa00d7";
                    assert!(
                        registry
                            .records
                            .iter()
                            .any(|r| r.uuid == template && r.parent == owner)
                    );
                    assert!(format!("{:?}", entry.props[2].1).contains(template));
                    assert!(result.asset_rows.contains(&format!("{template}.0")));
                }
                if mode == Mode::Members {
                    let section = Uuid::from_u128(0x94_0100 + offset).to_string();
                    assert!(
                        index
                            .sections
                            .iter()
                            .flat_map(|s| &s.entries)
                            .any(|r| r.object == section)
                    );
                    assert!(
                        registry
                            .records
                            .iter()
                            .any(|r| r.uuid == section && r.parent == owner)
                    );
                }
                if mode == Mode::Modules {
                    for suffix in [".0", ".2"] {
                        assert!(result.asset_rows.contains(&format!("{owner}{suffix}")));
                    }
                }
            }
        }
    }
    assert!(
        refused.is_empty(),
        "nonpersistent positive controls refused: {refused:?}"
    );
}
