use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps, names_tables::NamesTables, type_index::TypeIndex,
};

// Keep the processor member identities from the #821 composition fixture.
pub(super) const OWN_TEXT: u128 = 0x94_1000;
const ROWS: u128 = 0x94_1100;

// Data processor attributes have no storage properties. Only columns
// carry the two fill properties from the document attribute template.
fn processor_attribute(id: u128, name: &str, column: bool) -> String {
    let xml = owner_members::attribute_xml(&Uuid::from_u128(id).to_string(), name, false)
        .replace("<Indexing>DontIndex</Indexing>", "")
        .replace("<FullTextSearch>Use</FullTextSearch>", "")
        .replace("<DataHistory>Use</DataHistory>", "");
    if column {
        xml
    } else {
        xml.replace("<FillFromFillingValue>false</FillFromFillingValue>", "")
            .replace(r#"<FillValue xsi:type="xs:string"/>"#, "")
    }
}

#[derive(Clone, Copy)]
pub(super) enum ProcessorSection {
    Empty,
    WithAttributes,
    DefinedAttributes,
}

impl ProcessorSection {
    fn children(self, owner: &str) -> String {
        let section = owner_members::section_xml("Documents", owner, ROWS, 5, false)
            .replace("DocumentTabularSection", "DataProcessorTabularSection")
            .replace("<LineNumberLength>5</LineNumberLength>", "");
        let (header, _) = section.split_once("<ChildObjects>").unwrap();
        match self {
            Self::Empty => format!("{header}<ChildObjects/></TabularSection>"),
            Self::WithAttributes => {
                let own = processor_attribute(OWN_TEXT, "OwnText", false);
                let column = processor_attribute(ROWS + 5, "LineText", true);
                format!("{own}{header}<ChildObjects>{column}</ChildObjects></TabularSection>")
            }
            Self::DefinedAttributes => {
                let members = Self::WithAttributes.children(owner);
                let start = members.find("<Type>").unwrap();
                let end = members.find("</Type>").unwrap() + "</Type>".len();
                let pattern = &members[start..end];
                assert_eq!(members.matches(pattern).count(), 2);
                members.replace(
                    pattern,
                    "<Type><v8:TypeSet>cfg:DefinedType.CovResourceType</v8:TypeSet></Type>",
                )
            }
        }
    }
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    processor_section: Option<ProcessorSection>,
) {
    let platform = crate::combined_fixture_build(profile);
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    for (kind, folder) in [("Report", "Reports"), ("DataProcessor", "DataProcessors")] {
        let name = "CovTemplate";
        let mut xml = std::fs::read_to_string(public.join(folder).join(format!("{name}.xml"))).unwrap()
            .replace("<Synonym/>", "<Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>first\nsecond</v8:content></v8:item></Synonym>")
            .replace("<IncludeHelpInContents>false", "<IncludeHelpInContents>true")
            .replace("<UseStandardCommands>true", "<UseStandardCommands>false")
            .replace("<ExtendedPresentation/>", "<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Presentation</v8:content></v8:item></ExtendedPresentation>")
            .replace("<Explanation/>", "<Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Explanation</v8:content></v8:item></Explanation>");
        if kind == "DataProcessor"
            && let Some(section) = processor_section
        {
            xml = owner_members::append_children(&xml, &section.children(name));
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

pub(super) fn processor_pair(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    second_name: &str,
    defined: bool,
) {
    let public = business_task::public(profile);
    for (owner, name) in [
        ("CovTemplate", "Период"),
        ("CovExplanation_Cov", second_name),
    ] {
        let path = format!("DataProcessors/{owner}.xml");
        let xml = std::fs::read_to_string(public.join(&path)).unwrap();
        let mut attribute = processor_attribute(OWN_TEXT, name, false);
        if owner == "CovTemplate" {
            if defined {
                let start = attribute.find("<Type>").unwrap();
                let end = attribute.find("</Type>").unwrap() + "</Type>".len();
                attribute.replace_range(
                    start..end,
                    "<Type><v8:TypeSet>cfg:DefinedType.CovResourceType</v8:TypeSet></Type>",
                );
            }
            attribute.push_str(&processor_attribute(OWN_TEXT + 1, "Flag", false));
        }
        let xml = owner_members::append_children(&xml, &attribute);
        files.push((source.join(path), Arc::new(xml.into_bytes())));
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<DataProcessor>{owner}</DataProcessor></ChildObjects>"),
            )
            .into_bytes();
    }
}

#[test]
fn closed_index_keeps_both_processor_paths_and_rejects_unscoped_aliases() {
    use ibcmd_metadata_model::metadata_model::index::ConfigIndex;
    let root = std::path::Path::new("in-memory");
    let mut files = Vec::new();
    processor_pair(
        BootstrapProfile::Platform85,
        root,
        &mut b"<ChildObjects></ChildObjects>".to_vec(),
        &mut files,
        "СвойПериод",
        false,
    );
    let index = ConfigIndex::build_from_files_strict(root, &files).unwrap();
    let shared = Uuid::from_u128(OWN_TEXT).to_string();
    for path in [
        "DataProcessor.CovTemplate.Attribute.Период",
        "DataProcessor.CovExplanation_Cov.Attribute.СвойПериод",
    ] {
        assert_eq!(index.uuid_of(path), Some(shared.as_str()));
    }
    let first = std::str::from_utf8(&files[0].1).unwrap().to_owned();
    let section = ProcessorSection::WithAttributes.children("CovTemplate");
    let section = &section[section.find("<TabularSection ").unwrap()..];
    for invalid in [
        first.replace(&Uuid::from_u128(OWN_TEXT + 1).to_string(), &shared),
        owner_members::append_children(
            &first,
            &section.replace(&Uuid::from_u128(ROWS + 5).to_string(), &shared),
        ),
    ] {
        files[0].1 = Arc::new(invalid.into_bytes());
        let err = ConfigIndex::build_from_files_strict(root, &files).unwrap_err();
        assert!(
            err.to_string().contains("ambiguous closed child identity"),
            "{err:#}"
        );
    }
}

#[test]
fn processor_attribute_identity_includes_its_owner() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for second_name in ["Период", "СвойПериод"] {
            let (source, _) = source_with_additions(
                profile,
                false,
                None,
                false,
                None,
                SourceAdditions {
                    processor_pair: Some(second_name),
                    ..Default::default()
                },
            );
            let result = plan(
                &source,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let row = result
                .params
                .iter()
                .find(|r| r.name == rows::REGISTRY)
                .unwrap();
            let bytes = inflate(&row.bytes).unwrap();
            let registry = ibcmd_restructure_engine::si::parse(&bytes).unwrap();
            let id = Uuid::from_u128(OWN_TEXT).to_string();
            let attributes = registry
                .records
                .iter()
                .filter(|r| r.uuid == id)
                .collect::<Vec<_>>();
            assert_eq!(attributes.len(), 2);
            for (owner, name) in [
                ("CovTemplate", "Период"),
                ("CovExplanation_Cov", second_name),
            ] {
                let parent = registry.records.iter().find(|r| r.name == owner).unwrap();
                assert!(
                    attributes
                        .iter()
                        .any(|r| r.parent == parent.uuid && r.name == name)
                );
            }
            let change = |id| {
                ibcmd_restructure_engine::restructure::caches::registry::set_synonyms(
                    &bytes,
                    &[(id, vec![("ru".into(), "Новый".into())])],
                )
            };
            assert_eq!(
                change(Uuid::from_u128(OWN_TEXT + 1).to_string()).unwrap().1,
                1
            );
            assert!(
                change(id)
                    .unwrap_err()
                    .to_string()
                    .contains("ambiguous registry synonym target")
            );
        }
    }
}

#[test]
fn processor_attribute_cannot_alias_its_sibling_or_a_global_identity() {
    let profile = BootstrapProfile::Platform85;
    let (source, _) = source_with_additions(
        profile,
        false,
        Some(1),
        true,
        Some(MemberSource {
            line_length: 5,
            full_types: false,
        }),
        SourceAdditions {
            processor_pair: Some("СвойПериод"),
            ..Default::default()
        },
    );
    plan(&source, &options()).unwrap();
    let control = Uuid::from_u128(OWN_TEXT + 1).to_string();
    let (owner, raw) = descriptor_names(&source, "DataProcessor")
        .into_iter()
        .map(|id| {
            let text = String::from_utf8(inflate(&source.staged_rows[&id]).unwrap()).unwrap();
            (id, text)
        })
        .find(|(_, text)| text.contains(&control))
        .unwrap();
    // Direct sibling, physical catalog/document fields, section, section column and owner.
    for alias in [OWN_TEXT, 1001, 2001, 10000, 10005]
        .map(|n| Uuid::from_u128(n).to_string())
        .into_iter()
        .chain([owner.clone()])
    {
        let mut broken = source.clone();
        broken.staged_rows.insert(
            owner.clone(),
            deflate(raw.replace(&control, &alias).as_bytes()).unwrap(),
        );
        regenerate_versions(&mut broken);
        let failure = plan(&broken, &options()).unwrap_err();
        assert!(
            format!("{failure:#}").contains("duplicate initial metadata identity"),
            "{alias}: {failure:#}"
        );
    }
}

#[test]
fn shared_processor_attribute_cannot_own_a_uuid_only_type_dependency() {
    let (source, _) = source_with_additions(
        BootstrapProfile::Platform85,
        false,
        None,
        false,
        None,
        SourceAdditions {
            processor_pair: Some("СвойПериод"),
            defined: Some(defined_type_source::Case::Standalone),
            ..Default::default()
        },
    );
    let failure = plan(&source, &options()).unwrap_err();
    assert!(
        format!("{failure:#}").contains("ambiguous processor attribute type dependency"),
        "{failure:#}"
    );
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

fn processor_input(profile: BootstrapProfile, section: ProcessorSection) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        None,
        false,
        None,
        SourceAdditions {
            processor_section: Some(section),
            // Both EDT fill controls retain 8.3.27 compatibility on 8.5.1.
            compatibility_override: matches!(section, ProcessorSection::Empty)
                .then_some("Version8_3_27"),
            ..Default::default()
        },
    )
    .0
}

#[test]
fn data_processor_sections_preserve_owners_and_types() {
    use ibcmd_restructure::descriptor::{Coll, layout};
    use ibcmd_restructure_engine::restructure::caches::type_index::TypeSlot;

    let (section_class, column_class) = layout("DataProcessor")
        .unwrap()
        .collections
        .iter()
        .find_map(|&(class, collection)| match collection {
            Coll::TabularSections {
                attribute_class, ..
            } => Some((class, attribute_class)),
            _ => None,
        })
        .unwrap();
    let id = |n| Uuid::from_u128(n).to_string();
    let section = id(ROWS);
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let plain = plan(&input(profile, false), &options).unwrap();
        for mode in [ProcessorSection::Empty, ProcessorSection::WithAttributes] {
            let source = processor_input(profile, mode);
            let owner = descriptor_names(&source, "DataProcessor").remove(0);
            let result = plan(&source, &options).unwrap();
            assert_eq!(result.created_tables, plain.created_tables);
            let cache = |key: &str| {
                inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
            };
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let record = |uuid: &str| registry.records.iter().find(|r| r.uuid == uuid).unwrap();
            assert_eq!(record(&section).parent, owner);
            assert_eq!(registry.classes[record(&section).kind], section_class);
            let columns = registry.records.iter().filter(|r| r.parent == section);
            match mode {
                ProcessorSection::Empty => assert_eq!(columns.count(), 0),
                ProcessorSection::WithAttributes | ProcessorSection::DefinedAttributes => {
                    assert_eq!(record(&id(OWN_TEXT)).parent, owner);
                    let columns = columns.collect::<Vec<_>>();
                    assert_eq!(columns.len(), 1);
                    assert_eq!(columns[0].uuid, id(ROWS + 5));
                    assert_eq!(registry.classes[columns[0].kind], column_class);
                }
            }
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let group = index
                .sections
                .iter()
                .find(|s| s.class == section_class)
                .unwrap();
            assert_eq!(group.entries.len(), 1);
            assert_eq!(group.entries[0].object, section);
            assert_eq!(
                group.entries[0].types,
                [0, 1].map(|index| TypeSlot {
                    type_id: id(ROWS + 1 + u128::from(index) * 2),
                    value_id: id(ROWS + 2 + u128::from(index) * 2),
                    index,
                })
            );
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            assert!(
                names
                    .entries
                    .iter()
                    .all(|e| e.object != owner && e.object != section)
            );
        }
    }
}

#[test]
fn data_processor_section_tracks_defined_type_dependencies() {
    use ibcmd_metadata_model::metadata_model::export::object_names;
    use ibcmd_restructure::{
        brace::{Brace, NIL_UUID, parse_row_strict},
        service_cache::{TYPE_DEPENDANTS_PROPERTY, TYPE_DEPENDENCIES_PROPERTY, TYPE_PATTERN_CLASS},
    };
    use ibcmd_restructure_engine::restructure::caches::{
        facts::METADATA_REF, order::iteration_order,
    };

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        // The processor also needs the dependency cache when there are no physical owners.
        for mixed in [false, true] {
            let source = source_with_additions(
                profile,
                false,
                mixed.then_some(1),
                mixed,
                None,
                SourceAdditions {
                    processor_section: Some(ProcessorSection::DefinedAttributes),
                    defined: Some(defined_type_source::Case::Standalone),
                    ..Default::default()
                },
            )
            .0;
            let owner = descriptor_names(&source, "DataProcessor").remove(0);
            let alias = descriptor_names(&source, "DefinedType")
                .iter()
                .map(|id| {
                    let row = parse_row_strict(&inflate(&source.staged_rows[id]).unwrap()).unwrap();
                    object_names("DefinedType", &row).unwrap()
                })
                .find(|names| names.full_name == "DefinedType.CovResourceType")
                .unwrap()
                .types
                .remove(0)
                .type_id;
            let result = plan(&source, &options).unwrap();
            let row = result
                .params
                .iter()
                .find(|r| r.name == rows::HELP_PROPS)
                .unwrap();
            let help = HelpProps::parse(&inflate(&row.bytes).unwrap()).unwrap();
            let check = |key: &str, property: &str, ids: &[&str]| {
                let entry = help
                    .entries
                    .iter()
                    .find(|e| e.key == key)
                    .unwrap_or_else(|| {
                        panic!("missing dependency key {key} for property {property}")
                    });
                let mut list = vec![Brace::num(0), Brace::atom(ids.len())];
                list.extend(ids.iter().map(|id| {
                    Brace::List(vec![
                        Brace::str("#"),
                        Brace::atom(METADATA_REF),
                        Brace::List(vec![Brace::num(1), Brace::atom(*id)]),
                    ])
                }));
                let expected = Brace::List(vec![
                    Brace::str("#"),
                    Brace::atom(TYPE_PATTERN_CLASS),
                    Brace::List(list),
                ]);
                let actual = entry.props.iter().find(|(p, _)| p == property);
                assert_eq!(
                    actual.map(|(_, v)| v),
                    Some(&expected),
                    "{key} / {property}"
                );
            };
            let attribute = Uuid::from_u128(OWN_TEXT).to_string();
            let section = Uuid::from_u128(ROWS).to_string();
            let column = Uuid::from_u128(ROWS + 5).to_string();
            for id in [&attribute, &section, &column] {
                check(id, TYPE_DEPENDENCIES_PROPERTY, &[&alias]);
            }
            check(&owner, TYPE_DEPENDENCIES_PROPERTY, &[&alias, &alias]);
            check(
                &alias,
                TYPE_DEPENDANTS_PROPERTY,
                &[&attribute, &owner, &column, &section, &owner],
            );
            let order =
                iteration_order([&attribute, &owner, &column, &section].map(String::as_str))
                    .unwrap();
            check(NIL_UUID, TYPE_DEPENDANTS_PROPERTY, &[&alias]);
            check(NIL_UUID, TYPE_DEPENDENCIES_PROPERTY, &order);
        }
    }
}

#[test]
fn data_processor_section_rejects_missing_or_aliased_row_type() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let source = processor_input(profile, ProcessorSection::Empty);
        let owner = descriptor_names(&source, "DataProcessor").remove(0);
        let raw = String::from_utf8(inflate(&source.staged_rows[&owner]).unwrap()).unwrap();
        let row_type = Uuid::from_u128(ROWS + 3).to_string();
        assert_eq!(raw.matches(&row_type).count(), 1);
        for invalid in [Uuid::nil(), Uuid::from_u128(ROWS + 1)] {
            let mut broken = source.clone();
            let changed = raw.replace(&row_type, &invalid.to_string());
            broken
                .staged_rows
                .insert(owner.clone(), deflate(changed.as_bytes()).unwrap());
            regenerate_versions(&mut broken);
            plan(&broken, &options).expect_err("accepted missing or aliased section row type");
        }
    }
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
