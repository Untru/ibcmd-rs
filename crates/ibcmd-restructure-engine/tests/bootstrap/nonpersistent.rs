use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps, names_tables::NamesTables, type_index::TypeIndex,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    Standalone,
    Members,
    Forms,
    DefaultForm,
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
        if mode == Mode::Members {
            let attribute = attribute_xml(
                &Uuid::from_u128(0x94_0000 + offset).to_string(),
                "OwnText",
                false,
            );
            let section = section_xml("Documents", name, 0x94_0100 + offset, 5, false)
                .replace("DocumentTabularSection", &format!("{kind}TabularSection"));
            xml = xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{attribute}{section}</ChildObjects>"),
            );
        }
        if matches!(mode, Mode::Forms | Mode::DefaultForm) {
            let template=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain/Catalogs/CorpusList/Forms/ListForm.xml");
            let form = std::fs::read_to_string(template)
                .unwrap()
                .replace(
                    "c099c30b-8a08-45b0-be7d-9594366e78a5",
                    &Uuid::from_u128(0x94_0200 + offset).to_string(),
                )
                .replace("version=\"2.20\"", &format!("version=\"{version}\""));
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
            files.push((
                source.join(format!("{folder}/{name}/Forms/ListForm.xml")),
                Arc::new(form.into_bytes()),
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
                if matches!(mode, Mode::Forms | Mode::DefaultForm) {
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
