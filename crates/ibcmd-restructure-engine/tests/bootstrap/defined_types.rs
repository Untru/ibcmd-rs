use super::*;
use defined_type_source::Case;
use ibcmd_metadata_model::metadata_model::export::object_names;
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, parse_row_strict, serialize_row},
    service_cache::{TYPE_SET_ORDER, rows},
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::BootstrapPlan,
    caches::{
        help_props::HelpProps,
        order::iteration_order,
        root::{class_of_kind, collections, kind_of_class},
        type_index::{Entry, TypeIndex, TypeSlot},
        type_sets::TypeSets,
        xdto_types::XdtoModel,
    },
    names::DbNames,
};

fn cohort(profile: BootstrapProfile, case: Case) -> BootstrapInput {
    let physical = case != Case::Standalone;
    source_with_cohort(
        profile,
        false,
        physical.then_some(1),
        physical,
        None,
        false,
        Some(case),
    )
    .0
}

fn payloads(plan: &BootstrapPlan) -> BTreeMap<String, Vec<u8>> {
    plan.params
        .iter()
        .filter(|row| row.name.ends_with(".si"))
        .map(|row| (row.name.clone(), inflate(&row.bytes).unwrap()))
        .collect()
}

fn check_cache_layout(input: &BootstrapInput, before: &BootstrapPlan, after: &BootstrapPlan) {
    let root_id = ibcmd_restructure::configuration_service::parse_root_plain(
        &inflate(&input.staged_rows["root"]).unwrap(),
    )
    .unwrap()
    .configuration_uuid;
    let root = parse_row_strict(&inflate(&input.staged_rows[&root_id]).unwrap()).unwrap();
    let collection = collections(&root)
        .into_iter()
        .find(|c| kind_of_class(&c.class) == Some("DefinedType"))
        .unwrap();
    let mut baseline = payloads(before);
    let mut result = payloads(after);
    assert_eq!(baseline.len(), 16);
    assert_eq!(result.len(), 16);
    let mut sets = TypeSets::parse(&baseline.remove(rows::TYPE_SETS).unwrap()).unwrap();
    let actual_sets = TypeSets::parse(&result.remove(rows::TYPE_SETS).unwrap()).unwrap();
    let at = sets
        .sets
        .iter()
        .position(|(key, _)| key == "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63")
        .unwrap()
        + 1;
    let mut expected_sets = Vec::new();
    let mut expected_entries = BTreeMap::new();
    for id in &collection.objects {
        let tree = parse_row_strict(&inflate(&input.staged_rows[id]).unwrap()).unwrap();
        let names = object_names("DefinedType", &tree).unwrap();
        let [generated] = names.types.as_slice() else {
            panic!("one generated identity pair");
        };
        let mut pattern = names.type_definition.unwrap().as_list().unwrap().to_vec();
        assert_eq!(pattern.remove(0).as_str(), Some("Pattern"));
        expected_sets.push((generated.type_id.clone(), pattern));
        expected_entries.insert(
            id.as_str(),
            Entry {
                object: id.clone(),
                types: vec![TypeSlot {
                    type_id: generated.type_id.clone(),
                    value_id: generated.value_id.clone(),
                    index: 0,
                }],
            },
        );
    }
    sets.sets.splice(at..at, expected_sets);
    assert_eq!(actual_sets.sets, sets.sets);
    let mut index = TypeIndex::parse(&baseline.remove(rows::TYPE_INDEX).unwrap()).unwrap();
    let actual_index = TypeIndex::parse(&result.remove(rows::TYPE_INDEX).unwrap()).unwrap();
    let expected = iteration_order(collection.objects.iter().map(String::as_str))
        .unwrap()
        .into_iter()
        .map(|id| expected_entries.remove(id).unwrap())
        .collect::<Vec<_>>();
    let mut insertion = index
        .sections
        .iter()
        .map(|section| section.class.as_str())
        .collect::<Vec<_>>();
    // The physical section insertion history is independent from its
    // rendered hash-map order. In these controls it is Catalog, Document.
    if insertion.len() == 2 {
        insertion = [
            class_of_kind("Catalog").unwrap(),
            class_of_kind("Document").unwrap(),
        ]
        .into();
    }
    insertion.push(&collection.class);
    let section_order = iteration_order(insertion).unwrap();
    assert_eq!(
        actual_index
            .sections
            .iter()
            .map(|section| section.class.as_str())
            .collect::<Vec<_>>(),
        section_order
    );
    let mut actual = actual_index.sections;
    let position = actual
        .iter()
        .position(|s| s.class == collection.class)
        .unwrap();
    assert_eq!(actual.remove(position).entries, expected);
    actual.sort_by(|left, right| left.class.cmp(&right.class));
    index
        .sections
        .sort_by(|left, right| left.class.cmp(&right.class));
    assert_eq!(actual, index.sections);
    let registry_before =
        ibcmd_restructure_engine::si::parse(&baseline.remove(rows::REGISTRY).unwrap()).unwrap();
    let registry_after =
        ibcmd_restructure_engine::si::parse(&result.remove(rows::REGISTRY).unwrap()).unwrap();
    assert_eq!(baseline, result, "all thirteen other SI payloads unchanged");
    assert_eq!(
        registry_after.records.len(),
        registry_before.records.len() + collection.objects.len()
    );
    let owners = registry_after
        .records
        .iter()
        .filter(|record| registry_after.classes[record.kind] == collection.class)
        .map(|record| {
            assert_eq!(&record.parent, &root_id);
            record.uuid.clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(owners, collection.objects);
}

#[test]
fn defined_type_standalone_and_mixed_cache_graph_matches_measured_domains() {
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        for case in [Case::Standalone, Case::MixedDefined] {
            let input = cohort(profile, case);
            let baseline = if case == Case::Standalone {
                profile_input(profile)
            } else {
                cohort(profile, Case::MixedControl)
            };
            let before = plan(&baseline, &options).unwrap();
            let after = match plan(&input, &options) {
                Ok(plan) => plan,
                Err(error) => {
                    refused.push(format!("{profile:?}/{case:?}: {error:#}"));
                    continue;
                }
            };
            assert_eq!(after.schema.to_text(), before.schema.to_text());
            assert_eq!(after.created_tables, before.created_tables);
            if case == Case::Standalone {
                assert!(after.created_tables.is_empty());
                assert_eq!(after.names.max, before.names.max + 1);
                assert_eq!(
                    after.names.number_of(NIL_UUID, "Consts"),
                    Some(before.names.max + 1)
                );
                let names_row = &after
                    .params
                    .iter()
                    .find(|row| row.name == "DBNames")
                    .unwrap()
                    .bytes;
                assert_eq!(
                    DbNames::parse(&inflate(names_row).unwrap())
                        .unwrap()
                        .to_text(),
                    after.names.to_text()
                );
                assert!(
                    after
                        .params
                        .iter()
                        .any(|row| row.name == "DBNamesVersion-DBNames")
                );
            } else {
                assert_eq!(after.names.to_text(), before.names.to_text());
            }
            check_cache_layout(&input, &before, &after);
        }
    }
    assert!(
        refused.is_empty(),
        "measured DefinedType cases refused: {refused:?}"
    );
}

#[test]
fn initial_defined_alias_members_have_same_physical_and_xdto_domains_as_direct_types() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let source = cohort(profile, Case::AliasConsumers);
        let direct = plan(&cohort(profile, Case::DirectConsumers), &options).unwrap();
        let alias = plan(&source, &options).unwrap();
        assert_eq!(alias.schema.to_text(), direct.schema.to_text());
        assert_eq!(alias.names.to_text(), direct.names.to_text());
        assert_eq!(alias.created_tables, direct.created_tables);
        let mut alias_payloads = payloads(&alias);
        let mut direct_payloads = payloads(&direct);
        let direct_help =
            HelpProps::parse(&direct_payloads.remove(rows::HELP_PROPS).unwrap()).unwrap();
        let alias_help =
            HelpProps::parse(&alias_payloads.remove(rows::HELP_PROPS).unwrap()).unwrap();
        assert_defined_help_dependencies(&source, &direct_help, &alias_help);
        assert_eq!(alias_payloads, direct_payloads);
        let xdto = XdtoModel::parse(&payloads(&alias)[rows::XDTO]).unwrap().xml;
        for property in [
            "name=\"DefinedText\" type=\"xs:string\"",
            "<property name=\"DefinedMixed\" nillable=\"true\"/>",
            "name=\"DefinedRef\" type=\"d4p1:CatalogRef.CovOwnedProducts\"",
            "name=\"LineText\" type=\"d4p1:CatalogRef.CovOwnedProducts\"",
        ] {
            assert!(xdto.contains(property), "missing {property}");
        }
    }
}

#[test]
fn initial_defined_alias_consumer_refuses_unrepresented_reference_tail() {
    fn add_tail(value: &mut Brace, defined: &[String]) -> bool {
        let Some(items) = value.as_list_mut() else {
            return false;
        };
        if items.len() == 2
            && items[0].as_str() == Some("#")
            && items[1]
                .as_atom()
                .is_some_and(|id| defined.iter().any(|known| known == id))
        {
            items.push(Brace::num(17));
            return true;
        }
        items.iter_mut().any(|item| add_tail(item, defined))
    }
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let original = cohort(profile, Case::AliasConsumers);
        assert!(plan(&original, &options).is_ok());
        let ids = descriptor_names(&original, "DefinedType")
            .iter()
            .map(|id| {
                let row = parse_row_strict(&inflate(&original.staged_rows[id]).unwrap()).unwrap();
                object_names("DefinedType", &row).unwrap().types[0]
                    .type_id
                    .clone()
            })
            .collect::<Vec<_>>();
        for kind in ["Catalog", "Document"] {
            let mut invalid = original.clone();
            let owner = descriptor_names(&invalid, kind)
                .into_iter()
                .find(|id| {
                    let mut tree =
                        parse_row_strict(&inflate(&invalid.staged_rows[id]).unwrap()).unwrap();
                    if !add_tail(&mut tree, &ids) {
                        return false;
                    }
                    invalid
                        .staged_rows
                        .insert(id.clone(), deflate(&serialize_row(&tree)).unwrap());
                    true
                })
                .expect("alias consumer");
            let result = plan(&invalid, &options);
            assert!(
                result.is_err(),
                "unrepresented alias tail admitted: {profile:?}/{owner}"
            );
        }
    }
}

/// The saved both-profile native member controls show chronological repeated
/// occurrences, separate hash-ordered global maps and the dependency tail.
/// Assert exact inventories, payloads and outer key order for this public
/// Catalog/Document-only fixture independent of the production collector.
fn assert_defined_help_dependencies(input: &BootstrapInput, direct: &HelpProps, alias: &HelpProps) {
    use ibcmd_restructure_engine::restructure::caches::help_props::Entry as HelpEntry;
    let names_of = |kind: &str| {
        descriptor_names(input, kind)
            .into_iter()
            .map(|id| {
                let tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
                object_names(kind, &tree).unwrap()
            })
            .collect::<Vec<_>>()
    };
    let defs = names_of("DefinedType");
    let type_id = |name: &str| {
        defs.iter()
            .find(|d| d.full_name == format!("DefinedType.{name}"))
            .unwrap()
            .types[0]
            .type_id
            .clone()
    };
    let text = type_id("CovTemplate");
    let mixed = type_id("CovNetworkMixed");
    let reference = type_id("CovOwnedProductType");
    let mut uses = Vec::<(String, Vec<String>)>::new();
    let mut reverse = BTreeMap::<String, Vec<String>>::new();
    let mut ordinary_order = Vec::<String>::new();
    for (i, kind) in ["Catalog", "Document"].into_iter().enumerate() {
        let owners = names_of(kind);
        ordinary_order.extend(owners.iter().map(|o| o.uuid.clone()));
        let owner = owners
            .iter()
            .find(|o| o.full_name == format!("{kind}.CovTemplate"))
            .unwrap()
            .uuid
            .clone();
        let base = 0xda81700 + i as u128 * 128;
        let id = |delta| Uuid::from_u128(base + delta).to_string();
        uses.extend([
            (id(0), vec![text.clone()]),
            (
                owner.clone(),
                vec![
                    text.clone(),
                    mixed.clone(),
                    reference.clone(),
                    reference.clone(),
                ],
            ),
            (id(1), vec![mixed.clone()]),
            (id(2), vec![reference.clone()]),
            (id(37), vec![reference.clone()]),
            (id(32), vec![reference.clone()]),
        ]);
        reverse
            .entry(text.clone())
            .or_default()
            .extend([id(0), owner.clone()]);
        reverse
            .entry(mixed.clone())
            .or_default()
            .extend([id(1), owner.clone()]);
        reverse.entry(reference.clone()).or_default().extend([
            id(2),
            owner.clone(),
            id(37),
            id(32),
            owner,
        ]);
    }
    let dependants = iteration_order([text.as_str(), mixed.as_str(), reference.as_str()]).unwrap();
    let use_order = iteration_order(uses.iter().map(|(id, _)| id.as_str())).unwrap();
    let property = |ids: &[&str]| {
        let mut values = vec![Brace::num(0), Brace::atom(ids.len())];
        values.extend(ids.iter().map(|id| {
            Brace::List(vec![
                Brace::str("#"),
                Brace::atom("157fa490-4ce9-11d4-9415-008048da11f9"),
                Brace::List(vec![Brace::num(1), Brace::atom(*id)]),
            ])
        }));
        Brace::List(vec![
            Brace::str("#"),
            Brace::atom("9cd510d6-abfc-11d4-9434-004095e12fc7"),
            Brace::List(values),
        ])
    };
    let from_ids = |ids: &[String]| property(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let mut expected = direct
        .entries
        .iter()
        .map(|e| (e.key.clone(), e.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut insertion = ordinary_order;
    for id in &dependants {
        assert!(
            expected
                .insert(
                    (*id).to_owned(),
                    HelpEntry {
                        key: (*id).to_owned(),
                        props: vec![("23".into(), from_ids(&reverse[*id]))],
                    }
                )
                .is_none()
        );
        insertion.push((*id).to_owned());
    }
    expected.get_mut(NIL_UUID).unwrap().props = vec![
        ("23".into(), property(&dependants)),
        ("24".into(), property(&use_order)),
    ];
    insertion.push(NIL_UUID.to_owned());
    for id in &use_order {
        let (_, references) = uses.iter().find(|(key, _)| key == *id).unwrap();
        let entry = expected.entry((*id).to_owned()).or_insert_with(|| {
            insertion.push((*id).to_owned());
            HelpEntry {
                key: (*id).to_owned(),
                props: Vec::new(),
            }
        });
        entry.props.push(("24".into(), from_ids(references)));
    }
    let order = iteration_order(insertion.iter().map(String::as_str)).unwrap();
    let expected = HelpProps {
        entries: order
            .into_iter()
            .map(|id| expected.remove(id).unwrap())
            .collect(),
    };
    assert_eq!(
        alias.entries.len(),
        expected.entries.len(),
        "native declared-use HelpProps key census"
    );
    assert_eq!(
        alias, &expected,
        "native forward/reverse declared-use HelpProps"
    );
}

#[test]
fn defined_type_rejects_reserved_identity_and_unmeasured_recursive_or_auxiliary_patterns() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let original = cohort(profile, Case::Standalone);
        let ids = descriptor_names(&original, "DefinedType");
        assert_eq!(ids.len(), 2);
        assert!(plan(&original, &options).is_ok());
        for reserved in [TYPE_SET_ORDER[0], "fc01b5df-97fe-449b-83d4-218a090e681e"] {
            for slot in [1, 2] {
                let mut input = original.clone();
                let mut tree =
                    parse_row_strict(&inflate(&input.staged_rows[&ids[0]]).unwrap()).unwrap();
                tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[slot] = Brace::uuid(reserved);
                input
                    .staged_rows
                    .insert(ids[0].clone(), deflate(&serialize_row(&tree)).unwrap());
                let error = plan(&input, &options).unwrap_err();
                assert!(
                    format!("{error:#}").contains("reserved platform type-set"),
                    "{error:#}"
                );
            }
        }
        let mut input = original.clone();
        let mut tree = parse_row_strict(&inflate(&input.staged_rows[&ids[0]]).unwrap()).unwrap();
        let definition = tree.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        definition[4] = Brace::List(vec![
            Brace::str("Pattern"),
            Brace::List(vec![Brace::str("#"), definition[1].clone()]),
        ]);
        input
            .staged_rows
            .insert(ids[0].clone(), deflate(&serialize_row(&tree)).unwrap());
        assert!(plan(&input, &options).is_err());
        // An unresolved unconsumed alias must not publish an invalid TypeSets
        // pattern merely because no physical consumer visits it.
        let mut input = original.clone();
        let mut tree = parse_row_strict(&inflate(&input.staged_rows[&ids[0]]).unwrap()).unwrap();
        tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[4] = Brace::List(vec![
            Brace::str("Pattern"),
            Brace::List(vec![
                Brace::str("#"),
                Brace::uuid(&Uuid::from_u128(0xfedcba987654321).to_string()),
            ]),
        ]);
        input
            .staged_rows
            .insert(ids[0].clone(), deflate(&serialize_row(&tree)).unwrap());
        assert!(plan(&input, &options).is_err());
        let mut input = original.clone();
        input
            .staged_rows
            .insert(format!("{}.13", ids[0]), vec![0, 1, 2]);
        regenerate_versions(&mut input);
        assert!(plan(&input, &options).is_err());
    }
}
