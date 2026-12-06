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
        order::iteration_order,
        root::{class_of_kind, collections},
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
        .find(|c| c.class == class_of_kind("DefinedType").unwrap())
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
    let section_order = iteration_order(insertion.into_iter()).unwrap();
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
        let direct = plan(&cohort(profile, Case::DirectConsumers), &options).unwrap();
        let alias = plan(&cohort(profile, Case::AliasConsumers), &options).unwrap();
        assert_eq!(alias.schema.to_text(), direct.schema.to_text());
        assert_eq!(alias.names.to_text(), direct.names.to_text());
        assert_eq!(alias.created_tables, direct.created_tables);
        assert_eq!(payloads(&alias), payloads(&direct));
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
        for slot in [1, 2] {
            let mut input = original.clone();
            let mut tree =
                parse_row_strict(&inflate(&input.staged_rows[&ids[0]]).unwrap()).unwrap();
            tree.as_list_mut().unwrap()[1].as_list_mut().unwrap()[slot] =
                Brace::uuid(TYPE_SET_ORDER[0]);
            input
                .staged_rows
                .insert(ids[0].clone(), deflate(&serialize_row(&tree)).unwrap());
            let error = plan(&input, &options).unwrap_err();
            assert!(
                format!("{error:#}").contains("reserved platform type-set"),
                "{error:#}"
            );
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
        let mut input = original.clone();
        input
            .staged_rows
            .insert(format!("{}.13", ids[0]), vec![0, 1, 2]);
        regenerate_versions(&mut input);
        assert!(plan(&input, &options).is_err());
    }
}
