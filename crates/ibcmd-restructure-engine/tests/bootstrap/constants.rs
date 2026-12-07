//! Initial singleton admission, generated identities and inverse content map.
use super::*;
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, parse_row_strict, serialize_row},
    initial::InitialValue,
    service_cache::{self as protocol, rows},
};
use ibcmd_restructure_engine::restructure::caches::{
    help_props::HelpProps,
    names_tables::NamesTables,
    order::iteration_order,
    type_index::TypeIndex,
    type_sets::{TypeSets, member_id},
    xdto_types::XdtoModel,
};

fn cohort(profile: BootstrapProfile, mixed: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            constants: true,
            enums: mixed,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn initial_constant_type_and_option_caches_follow_closed_metadata_order() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let stage = cohort(profile, mixed);
            let plan = plan(
                &stage,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let cache = |name: &str| {
                inflate(
                    &plan
                        .params
                        .iter()
                        .find(|row| row.name == name)
                        .unwrap()
                        .bytes,
                )
                .unwrap()
            };
            let count = initial_constants::SCALARS.len()
                + if mixed {
                    initial_constants::REFS.len()
                } else {
                    0
                };
            let ids = (0..count)
                .map(initial_constants::owner_id)
                .collect::<Vec<_>>();
            let first = if mixed { 57 } else { 53 };
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let table_entries = names.entries.iter().take(count).collect::<Vec<_>>();
            for (i, (id, entry)) in ids.iter().zip(table_entries).enumerate() {
                let number = first + 2 * i as u64;
                assert_eq!(plan.names.number_of(id, "Const"), Some(number));
                assert_eq!(plan.names.number_of(id, "Fld"), Some(number + 1));
                assert_eq!(entry.object, *id);
                assert_eq!(entry.table.as_ref().unwrap().type_id, NIL_UUID);
                assert_eq!(entry.table.as_ref().unwrap().number, number);
                let group = plan
                    .initial_rows
                    .iter()
                    .find(|g| g.table() == format!("_Const{number}"))
                    .unwrap();
                assert_eq!(group.rows().len(), 1);
                assert_eq!(
                    group.rows()[0].last(),
                    Some(&InitialValue::ConstantRecordKey)
                );
                assert!(
                    group.definition().indexes[0].clustered && group.definition().indexes[0].unique
                );
                if i == 0 {
                    assert_eq!(group.rows()[0][0], InitialValue::Boolean(false));
                }
            }
            assert_eq!(names.entries[count].name, "Constants");

            let type_index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let index = type_index
                .sections
                .iter()
                .find(|s| s.class == protocol::CONSTANT_CLASS)
                .unwrap();
            let expected_order = iteration_order(ids.iter().map(String::as_str)).unwrap();
            assert_eq!(
                index
                    .entries
                    .iter()
                    .map(|e| e.object.as_str())
                    .collect::<Vec<_>>(),
                expected_order
            );
            for entry in &index.entries {
                let base = Uuid::parse_str(&entry.object).unwrap().as_u128();
                assert_eq!(entry.types.len(), 3);
                for (slot, n) in entry.types.iter().zip(0..3u32) {
                    assert_eq!(slot.index, n);
                    assert_eq!(
                        slot.type_id,
                        Uuid::from_u128(base + 1 + 2 * u128::from(n)).to_string()
                    );
                    assert_eq!(
                        slot.value_id,
                        Uuid::from_u128(base + 2 + 2 * u128::from(n)).to_string()
                    );
                }
            }
            let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            for id in &ids {
                let value_manager =
                    Uuid::from_u128(Uuid::parse_str(id).unwrap().as_u128() + 3).to_string();
                assert_eq!(
                    sets.sets
                        .iter()
                        .flat_map(|(_, members)| members.iter())
                        .filter(|m| member_id(m) == Some(&value_manager))
                        .count(),
                    1
                );
            }
            let xdto = XdtoModel::parse(&cache(rows::XDTO)).unwrap().xml;
            for (name, _) in initial_constants::SCALARS {
                assert!(xdto.contains(&format!("ConstantValueManager.Generated{name}")));
                assert!(xdto.contains(&format!("ConstantValueKey.Generated{name}")));
            }
            assert!(xdto.contains("<property name=\"Value\" type=\"xs:boolean\"/>"));
            assert!(xdto.contains("<property name=\"Value\" type=\"xs:decimal\"/>"));
            let help = HelpProps::parse(&cache(rows::HELP_PROPS)).unwrap();
            let alias = Uuid::from_u128(initial_constants::TYPE_ID).to_string();
            let flag = help.entries.iter().find(|e| e.key == ids[0]).unwrap();
            let inverse = help.entries.iter().find(|e| e.key == alias).unwrap();
            assert!(
                flag.props
                    .iter()
                    .any(|(id, value)| id == protocol::TYPE_DEPENDENCIES_PROPERTY
                        && format!("{value:?}").contains(&alias))
            );
            assert!(
                inverse
                    .props
                    .iter()
                    .any(|(id, value)| id == protocol::TYPE_DEPENDANTS_PROPERTY
                        && format!("{value:?}").contains(&ids[0]))
            );

            let option_a = Uuid::from_u128(initial_constants::OPTION_BASE).to_string();
            let option_b = Uuid::from_u128(initial_constants::OPTION_BASE + 1).to_string();
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let mut expected = BTreeMap::from([
                (ids[0].clone(), vec![option_a.clone(), option_b]),
                (ids[1].clone(), vec![option_a.clone()]),
            ]);
            if mixed {
                let catalog = registry
                    .records
                    .iter()
                    .find(|r| {
                        r.name == "CovTemplate"
                            && registry.classes[r.kind] == "cf4abea6-37b2-11d4-940f-008048da11f9"
                    })
                    .unwrap();
                expected.insert(catalog.uuid.clone(), vec![option_a]);
            }
            let order = iteration_order(
                registry
                    .records
                    .iter()
                    .filter(|r| expected.contains_key(&r.uuid))
                    .map(|r| r.uuid.as_str()),
            )
            .unwrap();
            let raw = parse_row_strict(&cache(protocol::CACHE_CF8B5E0F)).unwrap();
            let body = raw.as_list().unwrap()[1].as_list().unwrap();
            assert_eq!(
                body[0].as_atom().unwrap().parse::<usize>().unwrap(),
                expected.len()
            );
            let mut at = 1;
            for id in order {
                assert_eq!(body[at].as_atom(), Some(id));
                let options = expected.remove(id).unwrap();
                assert_eq!(
                    body[at + 1].as_atom().unwrap().parse::<usize>().unwrap(),
                    options.len()
                );
                assert_eq!(
                    body[at + 2..at + 2 + options.len()]
                        .iter()
                        .map(|v| v.as_atom().unwrap())
                        .collect::<Vec<_>>(),
                    options.iter().map(String::as_str).collect::<Vec<_>>()
                );
                at += 2 + options.len();
            }
            assert!(expected.is_empty());
            assert_eq!(at, body.len());
        }
    }
}

fn replace_atom(tree: &mut Brace, from: &str, to: &str) -> usize {
    if tree.as_atom() == Some(from) {
        *tree = Brace::atom(to);
        return 1;
    }
    tree.as_list_mut().map_or(0, |children| {
        children
            .iter_mut()
            .map(|item| replace_atom(item, from, to))
            .sum()
    })
}

fn prepend_binary_item(tree: &mut Brace) -> usize {
    let Some(items) = tree.as_list_mut() else {
        return 0;
    };
    if items.first().and_then(Brace::as_str) == Some("Pattern") {
        items.insert(1, Brace::List(vec![Brace::str("R")]));
        return 1;
    }
    items.iter_mut().map(prepend_binary_item).sum()
}

#[test]
fn initial_constant_does_not_invent_undefined_value_storage_for_binary_data() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let stage = cohort(profile, false);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        plan(&stage, &options).unwrap();
        // The non-location String singleton plus unqualified BinaryData.
        // R sorts ahead of the scalar S; the complete simple descriptor can
        // still roundtrip. BinaryData is not the measured ValueStorage type.
        for (owner, context) in [
            (initial_constants::owner_id(1), "direct"),
            (
                Uuid::from_u128(initial_constants::TYPE_ID - 1).to_string(),
                "alias",
            ),
        ] {
            let mut changed = stage.clone();
            let mut tree =
                parse_row_strict(&inflate(&changed.staged_rows[&owner]).unwrap()).unwrap();
            assert_eq!(prepend_binary_item(&mut tree), 1);
            changed
                .staged_rows
                .insert(owner, deflate(&serialize_row(&tree)).unwrap());
            match plan(&changed, &options) {
                Ok(_) => accepted.push((profile, context)),
                Err(error) => assert!(
                    format!("{error:#}").contains("BinaryData is not ValueStorage"),
                    "{context}: {error:#}"
                ),
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "unmeasured BinaryData constant accepted: {accepted:?}"
    );
}

#[test]
fn initial_constant_and_option_refuse_unrepresented_or_unbound_state() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = cohort(profile, false);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        plan(&source, &opts).unwrap();
        let constant = initial_constants::owner_id(0);
        let option = Uuid::from_u128(initial_constants::OPTION_BASE).to_string();
        for fault in [
            "nonboolean",
            "unknown",
            "duplicate-content",
            "raw-reserved",
            "history",
            "nil-generated",
            "unmeasured-asset",
        ] {
            let mut input = source.clone();
            let owner = if matches!(fault, "nonboolean" | "unknown" | "duplicate-content") {
                &option
            } else {
                &constant
            };
            let mut tree = parse_row_strict(&inflate(&input.staged_rows[owner]).unwrap()).unwrap();
            match fault {
                "nonboolean" | "unknown" => {
                    // The simple descriptor's measured version-2 envelope,
                    // not the generic owner slot layout used for Constants.
                    let [_, _, location, _, _] = tree.as_list_mut().unwrap()[1]
                        .as_list_mut()
                        .unwrap()
                        .as_mut_slice()
                    else {
                        panic!("unexpected option fixture envelope")
                    };
                    let target = if fault == "nonboolean" {
                        initial_constants::owner_id(1)
                    } else {
                        Uuid::from_u128(0xdeaded).to_string()
                    };
                    assert_eq!(replace_atom(location, &constant, &target), 1);
                }
                "duplicate-content" => {
                    let [_, _, _, content, _] = tree.as_list_mut().unwrap()[1]
                        .as_list_mut()
                        .unwrap()
                        .as_mut_slice()
                    else {
                        panic!("unexpected option fixture envelope")
                    };
                    let body = content.as_list_mut().unwrap();
                    let next = body[1].as_atom().unwrap().parse::<u32>().unwrap() + 1;
                    body[1] = Brace::atom(next);
                    body.push(body[2].clone());
                }
                "raw-reserved" | "history" => {
                    // The version-16 simple Constant's reserved field is
                    // intentionally not exported by the tolerant reader.
                    let record = tree.as_list_mut().unwrap()[1].as_list_mut().unwrap();
                    assert_eq!(record.len(), 17);
                    assert_eq!(record[0].as_atom(), Some("16"));
                    let (position, value) = if fault == "raw-reserved" {
                        (11, 42)
                    } else {
                        (12, 1)
                    };
                    assert_eq!(record[position].as_atom(), Some("0"));
                    record[position] = Brace::num(value);
                }
                "nil-generated" => {
                    let generated = Uuid::from_u128(initial_constants::OWNER_BASE + 1).to_string();
                    assert_eq!(replace_atom(&mut tree, &generated, NIL_UUID), 1);
                }
                "unmeasured-asset" => {
                    input
                        .staged_rows
                        .insert(format!("{constant}.unknown"), deflate(b"0").unwrap());
                    regenerate_versions(&mut input);
                }
                _ => unreachable!(),
            }
            input
                .staged_rows
                .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
            let before = input.staged_rows.clone();
            let error = plan(&input, &opts).unwrap_err();
            let message = format!("{error:#}");
            let expected = match fault {
                "nonboolean" => Some("functional option requires a boolean store"),
                "raw-reserved" => Some("unrepresented stored descriptor field"),
                "history" => Some("unmeasured initial constant form or history"),
                _ => None,
            };
            if let Some(expected) = expected {
                assert!(message.contains(expected), "{fault}: {message}");
            }
            assert_eq!(input.staged_rows, before);
        }
    }
}
