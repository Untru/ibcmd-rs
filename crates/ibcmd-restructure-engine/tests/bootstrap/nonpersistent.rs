use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps, names_tables::NamesTables, type_index::TypeIndex,
};

pub(super) fn extend_source(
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
    for (kind, folder) in [("Report", "Reports"), ("DataProcessor", "DataProcessors")] {
        let name = "CovTemplate";
        let xml = std::fs::read_to_string(public.join(folder).join(format!("{name}.xml"))).unwrap()
            .replace("<Synonym/>", "<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>first\nsecond</v8:content></v8:item></Synonym>")
            .replace("<IncludeHelpInContents>false", "<IncludeHelpInContents>true")
            .replace("<UseStandardCommands>true", "<UseStandardCommands>false")
            .replace("<ExtendedPresentation/>", "<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Presentation</v8:content></v8:item></ExtendedPresentation>")
            .replace("<Explanation/>", "<Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Explanation</v8:content></v8:item></Explanation>");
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

fn input(profile: BootstrapProfile, mixed: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            plain_owners: true,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn plain_owners_publish_both_generations_without_relations() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for mixed in [false, true] {
            let input = input(profile, mixed);
            let result = plan(&input, &options).unwrap();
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
            for kind in ["Report", "DataProcessor"] {
                let owner = descriptor_names(&input, kind).pop().unwrap();
                let record = registry.records.iter().find(|r| r.uuid == owner).unwrap();
                assert!(cache(rows::REGISTRY)[record.start..record.end].ends_with(b",1,0"));
                let registry_bytes = cache(rows::REGISTRY);
                let text =
                    std::str::from_utf8(&registry_bytes[record.synonyms.0..record.synonyms.1])
                        .unwrap();
                assert!(text.contains("first\r\nsecond"), "{text:?}");
                let texts =
                    ibcmd_restructure_engine::restructure::caches::synonyms::Synonyms::parse(
                        &cache(rows::SYNONYMS),
                    )
                    .unwrap();
                for value in ["Presentation", "Explanation"] {
                    assert!(
                        texts
                            .sections
                            .iter()
                            .flat_map(|s| &s.entries)
                            .any(|(id, text)| id == &owner && format!("{text:?}").contains(value))
                    );
                }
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
                assert!(entry.props.iter().all(|(_, value)| {
                    format!("{value:?}").contains(ibcmd_restructure::brace::NIL_UUID)
                }));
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
            }
        }
    }
}

#[test]
fn generated_alias_and_unmeasured_asset_stop_publication() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for kind in ["Report", "DataProcessor"] {
            let mut broken = input(profile, false);
            let owner = descriptor_names(&broken, kind).pop().unwrap();
            let raw = inflate(&broken.staged_rows[&owner]).unwrap();
            let tree = ibcmd_metadata_model::metadata_model::brace::parse_row(&raw).unwrap();
            let names =
                ibcmd_metadata_model::metadata_model::export::object_names(kind, &tree).unwrap();
            let id = &names.types.first().unwrap().type_id;
            let mutated = String::from_utf8(raw).unwrap().replace(id, &owner);
            broken
                .staged_rows
                .insert(owner.clone(), deflate(mutated.as_bytes()).unwrap());
            regenerate_versions(&mut broken);
            let failure = plan(&broken, &options).expect_err("accepted generated owner alias");
            assert!(format!("{failure:#}").contains("identity"), "{failure:#}");

            for suffix in [".0", ".2"] {
                let mut extra = input(profile, false);
                extra.staged_rows.insert(
                    format!("{owner}{suffix}"),
                    deflate(b"\xEF\xBB\xBF// ok\r\n").unwrap(),
                );
                regenerate_versions(&mut extra);
                let failure = plan(&extra, &options).expect_err("accepted unmeasured asset");
                assert!(
                    format!("{failure:#}").contains("unmeasured auxiliary asset"),
                    "{failure:#}"
                );
            }
        }
    }
}

#[test]
fn initial_explanations_cover_physical_and_nonpersistent_owners() {
    use ibcmd_restructure_engine::restructure::caches::synonyms::{PROPERTY_SECTIONS, Synonyms};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let (input, _) = source_with_additions(
            profile,
            false,
            Some(1),
            true,
            None,
            SourceAdditions {
                plain_owners: true,
                explained_tables: true,
                ..Default::default()
            },
        );
        let result = plan(&input, &options).unwrap();
        let row = result
            .params
            .iter()
            .find(|r| r.name == rows::SYNONYMS)
            .unwrap();
        let texts = Synonyms::parse(&inflate(&row.bytes).unwrap()).unwrap();
        let index = PROPERTY_SECTIONS
            .iter()
            .find(|(key, _)| *key == "Explanation")
            .unwrap()
            .1;
        let entries = &texts.sections[index].entries;
        assert_eq!(entries.len(), 4);
        for (kind, expected) in [
            ("Catalog", "Catalogs"),
            ("Document", "Documents"),
            ("Report", "Explanation"),
            ("DataProcessor", "Explanation"),
        ] {
            let id = descriptor_names(&input, kind).pop().unwrap();
            let value = Synonyms::value(&[("ru".into(), expected.into())]);
            assert!(entries.contains(&(id, value)));
        }
    }
}

#[test]
fn type_index_visits_reports_and_processors_before_constants() {
    use ibcmd_restructure_engine::restructure::caches::{
        order::iteration_order, root::kind_of_class,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let (input, _) = source_with_additions(
            profile,
            false,
            Some(1),
            true,
            None,
            SourceAdditions {
                constants: true,
                plain_owners: true,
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
        let row = result
            .params
            .iter()
            .find(|r| r.name == rows::TYPE_INDEX)
            .unwrap();
        let sections = TypeIndex::parse(&inflate(&row.bytes).unwrap())
            .unwrap()
            .sections;
        let classes = [
            "Catalog",
            "Document",
            "Report",
            "DataProcessor",
            "Constant",
            "DefinedType",
        ]
        .map(|kind| {
            sections
                .iter()
                .find(|s| kind_of_class(&s.class) == Some(kind))
                .unwrap()
                .class
                .as_str()
        });
        assert_eq!(
            sections
                .iter()
                .map(|s| s.class.as_str())
                .collect::<Vec<_>>(),
            iteration_order(classes).unwrap()
        );
    }
}

#[test]
fn property_order_defers_reference_only_enum_after_report() {
    use ibcmd_restructure_engine::restructure::caches::order::iteration_order;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let (input, _) = source_with_additions(
            profile,
            false,
            None,
            false,
            None,
            SourceAdditions {
                enums: true,
                plain_owners: true,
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
        let row = result
            .params
            .iter()
            .find(|r| r.name == rows::HELP_PROPS)
            .unwrap();
        let help = HelpProps::parse(&inflate(&row.bytes).unwrap()).unwrap();
        let ids = |kind| descriptor_names(&input, kind);
        let quick = ids("Enum");
        let processor = ids("DataProcessor");
        let report = ids("Report");
        let expected = [
            quick[0].as_str(),
            processor[0].as_str(),
            report[0].as_str(),
            quick[1].as_str(),
            ibcmd_restructure::brace::NIL_UUID,
        ];
        assert_eq!(
            help.entries
                .iter()
                .map(|e| e.key.as_str())
                .collect::<Vec<_>>(),
            iteration_order(expected).unwrap()
        );
    }
}

#[test]
fn neither_half_of_a_generated_pair_can_be_a_builtin_type() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for kind in ["Report", "DataProcessor"] {
            for value in [false, true] {
                let mut data = input(profile, false);
                let owner = descriptor_names(&data, kind).pop().unwrap();
                let raw = inflate(&data.staged_rows[&owner]).unwrap();
                let tree = ibcmd_metadata_model::metadata_model::brace::parse_row(&raw).unwrap();
                let names = ibcmd_metadata_model::metadata_model::export::object_names(kind, &tree)
                    .unwrap();
                let pair = names.types.first().unwrap();
                let original = if value { &pair.value_id } else { &pair.type_id };
                let changed = String::from_utf8(raw)
                    .unwrap()
                    .replace(original, "fc01b5df-97fe-449b-83d4-218a090e681e");
                data.staged_rows
                    .insert(owner, deflate(changed.as_bytes()).unwrap());
                regenerate_versions(&mut data);
                assert!(plan(&data, &options).is_err(), "{kind} value={value}");
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ManagedOwner {
    Processor,
    Report,
}

impl ManagedOwner {
    fn source(self) -> (&'static str, &'static str, usize) {
        match self {
            Self::Processor => ("DataProcessor", "CovModernOwnedProcessor", 9),
            Self::Report => ("Report", "CovErpParityLegacyReport", 1),
        }
    }

    pub(super) fn append(
        self,
        profile: BootstrapProfile,
        source: &std::path::Path,
        configuration: &mut Vec<u8>,
        files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    ) {
        let public = business_task::public(profile);
        let (kind, owner, _) = self.source();
        let path = PathBuf::from(format!("{kind}s")).join(owner);
        let forms = path.join("Forms");
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<{kind}>{owner}</{kind}></ChildObjects>"),
            )
            .into_bytes();
        for path in std::iter::once(path.with_extension("xml")).chain(
            std::fs::read_dir(public.join(&forms))
                .unwrap()
                .map(|entry| forms.join(entry.unwrap().file_name()))
                .filter(|file| file.extension().is_some_and(|x| x == "xml")),
        ) {
            files.push((
                source.join(&path),
                Arc::new(std::fs::read(public.join(path)).unwrap()),
            ));
        }
    }
}

#[test]
fn processor_managed_forms_belong_to_the_declaring_owner_and_require_their_bodies() {
    check_managed_forms(BootstrapProfile::Platform85, ManagedOwner::Processor);
}

#[test]
fn report_managed_form_belongs_to_the_declaring_owner_and_requires_its_body() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        check_managed_forms(profile, ManagedOwner::Report);
    }
}

fn check_managed_forms(profile: BootstrapProfile, source: ManagedOwner) {
    let (kind, _, count) = source.source();
    let mut input = source_with_additions(
        profile,
        false,
        None,
        false,
        None,
        SourceAdditions {
            managed_owner: Some(source),
            compatibility_override: matches!(source, ManagedOwner::Report)
                .then_some("Version8_3_27"),
            ..Default::default()
        },
    )
    .0;
    let options = BootstrapOptions {
        profile,
        ..options()
    };
    let result = plan(&input, &options).unwrap();
    let registry = ibcmd_restructure_engine::si::parse(
        &inflate(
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
    let owner = descriptor_names(&input, kind).remove(0);
    let forms =
        ibcmd_metadata_model::metadata_model::export::names::owned_objects_with_classes_strict(
            &ibcmd_restructure::brace::parse_row_strict(
                &inflate(&input.staged_rows[&owner]).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
    assert_eq!(forms.len(), count);
    let mut records = registry
        .records
        .iter()
        .filter(|record| record.parent == owner);
    for (class, kind, id) in &forms {
        let record = records.next().unwrap();
        assert_eq!(record.uuid, *id);
        assert_eq!(registry.classes[record.kind], *class);
        assert_eq!(*kind, "Form");
        assert!(result.asset_rows.contains(&format!("{id}.0")));
    }
    assert!(records.next().is_none());
    if matches!(source, ManagedOwner::Report) && profile == BootstrapProfile::Platform85 {
        use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
        let original = input.staged_rows[&owner].clone();
        let mut tree = parse_row_strict(&inflate(&original).unwrap()).unwrap();
        let record = tree.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        assert_eq!(record.last(), Some(&Brace::nil_uuid()));
        *record.last_mut().unwrap() = Brace::atom(&forms[0].2);
        input
            .staged_rows
            .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
        regenerate_versions(&mut input);
        let Err(error) = plan(&input, &options) else {
            panic!("unrepresented AuxiliaryVariantForm")
        };
        assert!(
            format!("{error:#}").contains("AuxiliaryVariantForm"),
            "{error:#}"
        );
        input.staged_rows.insert(owner.clone(), original);
    }
    input
        .staged_rows
        .remove(&format!("{}.0", forms[0].2))
        .unwrap();
    regenerate_versions(&mut input);
    let Err(error) = plan(&input, &options) else {
        panic!("missing managed bundle")
    };
    assert!(
        format!("{error:#}").contains("missing owned Form bundle"),
        "{error:#}"
    );
}
