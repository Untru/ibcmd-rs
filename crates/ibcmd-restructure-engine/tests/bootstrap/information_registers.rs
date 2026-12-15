use super::*;
use ibcmd_metadata_model::metadata_model::export::object_names;
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, parse_row_strict, serialize_row},
    service_cache::rows,
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::BootstrapPlan,
    caches::{
        help_props::HelpProps,
        names_tables::NamesTables,
        type_index::TypeIndex,
        type_sets::{TypeSets, member_id},
        xdto_types::XdtoModel,
    },
};
use information_register_source::Case;

fn cohort(profile: BootstrapProfile, case: Case) -> BootstrapInput {
    let mixed = case == Case::Complete;
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            enums: mixed,
            information_registers: Some(case),
            ..Default::default()
        },
    )
    .0
}

fn cache(plan: &BootstrapPlan, key: &str) -> Vec<u8> {
    inflate(
        &plan
            .params
            .iter()
            .find(|row| row.name == key)
            .unwrap()
            .bytes,
    )
    .unwrap()
}

fn stored_names(
    input: &BootstrapInput,
    kind: &str,
    id: &str,
) -> ibcmd_metadata_model::metadata_model::export::ObjectNames {
    object_names(
        kind,
        &parse_row_strict(&inflate(&input.staged_rows[id]).unwrap()).unwrap(),
    )
    .unwrap()
}

#[test]
fn initial_information_registers_cover_measured_independent_periodic_and_recorder_relations() {
    let mut failures = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for case in [
            Case::Plain,
            Case::Periodic,
            Case::Recorders,
            Case::Types,
            Case::Complete,
        ] {
            let input = cohort(profile, case);
            let output = match plan(&input, &opts) {
                Ok(output) => output,
                Err(error) => {
                    failures.push(format!("{profile:?}/{case:?}: {error:#}"));
                    continue;
                }
            };
            let registry =
                ibcmd_restructure_engine::si::parse(&cache(&output, rows::REGISTRY)).unwrap();
            let names = NamesTables::parse(&cache(&output, rows::NAMES_TABLES)).unwrap();
            let index = TypeIndex::parse(&cache(&output, rows::TYPE_INDEX)).unwrap();
            let sets = TypeSets::parse(&cache(&output, rows::TYPE_SETS)).unwrap();
            let xdto = XdtoModel::parse(&cache(&output, rows::XDTO)).unwrap().xml;
            let help = HelpProps::parse(&cache(&output, rows::HELP_PROPS)).unwrap();
            let owner = parse_row_strict(&cache(&output, rows::OWNER_MAP)).unwrap();
            let mut recorder_ids = Vec::new();
            let ids = descriptor_names(&input, "InformationRegister");
            assert_eq!(
                output
                    .params
                    .iter()
                    .filter(|row| row.name.ends_with(".si"))
                    .count(),
                16
            );
            for id in &ids {
                let facts = stored_names(&input, "InformationRegister", id);
                let tree = parse_row_strict(&inflate(&input.staged_rows[id]).unwrap()).unwrap();
                let owner_record = tree.as_list().unwrap()[1].as_list().unwrap();
                let periodic = owner_record[18].as_atom() != Some("0");
                let subordinate = owner_record[19].as_atom() == Some("1");
                let first = periodic && owner_record[35].as_atom() == Some("1");
                let last = periodic && owner_record[34].as_atom() == Some("1");
                if subordinate {
                    recorder_ids.push(id.as_str());
                }
                let table_number = output.names.number_of(id, "InfoRg").unwrap();
                let table_name = format!("InfoRg{table_number}");
                let schema = output.schema.named(&table_name).unwrap();
                let table = output
                    .created_tables
                    .iter()
                    .find(|table| table.name == format!("_{table_name}"))
                    .unwrap();
                let fields = schema.fields().unwrap();
                assert!(table.columns.iter().all(|column| !column.nullable));
                assert_eq!(fields.iter().any(|field| field.name == "Period"), periodic);
                assert_eq!(
                    fields.iter().any(|field| field.name == "Recorder"),
                    subordinate
                );
                if subordinate {
                    assert_eq!(fields[0].name, "Recorder");
                    assert_eq!(fields[1].name, "LineNo");
                    assert_eq!(fields[2].name, "Active");
                }
                let full_name = &facts.full_name;
                let members = ["Dimension", "Resource", "Attribute"]
                    .into_iter()
                    .flat_map(|kind| {
                        facts.children.iter().filter(move |(name, _)| {
                            name.starts_with(&format!("{}.{}.", full_name, kind))
                        })
                    })
                    .map(|(_, child)| {
                        format!("Fld{}", output.names.number_of(child, "Fld").unwrap())
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    fields
                        .iter()
                        .filter(|field| field.name.starts_with("Fld"))
                        .map(|f| f.name.clone())
                        .collect::<Vec<_>>(),
                    members
                );
                let indexes = schema.indexes().unwrap();
                let dims = indexes.iter().find(|i| i.name == "ByDims").unwrap();
                assert_eq!(dims.unique, !subordinate);
                assert_eq!(dims.clustered, !subordinate);
                assert_eq!(indexes.len(), if periodic || subordinate { 2 } else { 1 });
                if periodic {
                    assert!(indexes.iter().any(|i| i.name == "ByPeriod"
                        && i.unique
                        && !i.clustered
                        && i.fields[0] == "Period"));
                }
                if subordinate {
                    assert!(indexes.iter().any(|i| i.name == "ByRecorder"
                        && i.unique
                        && i.clustered
                        && i.fields == ["Recorder", "LineNo"]));
                }
                for (kind, present) in [
                    ("InfoRgOpt", first || last),
                    ("InfoRgSL", last),
                    ("InfoRgSF", first),
                ] {
                    assert_eq!(
                        output.names.number_of(id, kind).is_some(),
                        present,
                        "{kind} for {}",
                        facts.full_name
                    );
                    if let Some(no) = output.names.number_of(id, kind) {
                        assert!(
                            output
                                .created_tables
                                .iter()
                                .any(|t| t.name == format!("_{kind}{no}"))
                        );
                    }
                }
                assert!(
                    output
                        .initial_rows
                        .iter()
                        .all(|r| r.definition().name != table.name)
                );
                let record = registry.records.iter().find(|r| r.uuid == *id).unwrap();
                assert_eq!(
                    registry.classes[record.kind],
                    "13134201-f60b-11d5-a3c7-0050bae0a776"
                );
                let actual = registry
                    .records
                    .iter()
                    .filter(|r| r.parent == *id)
                    .map(|r| r.uuid.as_str())
                    .collect::<Vec<_>>();
                let grouped = ["Resource", "Attribute", "Dimension"]
                    .into_iter()
                    .flat_map(|kind| {
                        facts.children.iter().filter(move |(name, _)| {
                            name.starts_with(&format!("{}.{}.", full_name, kind))
                        })
                    })
                    .map(|(_, child)| child.as_str())
                    .collect::<Vec<_>>();
                assert_eq!(actual, grouped);
                let slot = index
                    .sections
                    .iter()
                    .flat_map(|s| &s.entries)
                    .find(|e| e.object == *id)
                    .unwrap();
                assert_eq!(slot.types.len(), 7);
                for (i, (actual, expected)) in slot.types.iter().zip(&facts.types).enumerate() {
                    assert_eq!(actual.index, i as u32);
                    assert_eq!(actual.type_id, expected.type_id);
                    assert_eq!(actual.value_id, expected.value_id);
                }
                let record_set = sets
                    .sets
                    .iter()
                    .find(|(id, _)| id == "07a69271-b204-40d7-842e-a5ce48c0c9bc")
                    .unwrap();
                assert!(
                    record_set
                        .1
                        .iter()
                        .any(|m| member_id(m) == Some(slot.types[4].type_id.as_str()))
                );
                let entries = names
                    .entries
                    .iter()
                    .filter(|e| e.object == *id)
                    .collect::<Vec<_>>();
                assert_eq!(entries.len(), if periodic { 3 } else { 1 });
                assert_eq!(entries[0].name, facts.full_name);
                assert_eq!(entries[0].table.as_ref().unwrap().number, table_number);
                assert_eq!(entries[0].table.as_ref().unwrap().type_id, NIL_UUID);
                if periodic {
                    assert_eq!(entries[1].name, format!("{}.SliceFirst", facts.full_name));
                    assert_eq!(entries[2].name, format!("{}.SliceLast", facts.full_name));
                    assert!(entries[1].table.is_none() && entries[2].table.is_none());
                }
                let p = help.entries.iter().find(|e| e.key == *id).unwrap();
                assert_eq!(
                    p.props[0],
                    (
                        "7".to_owned(),
                        Brace::List(vec![Brace::str("N"), Brace::flag(subordinate)])
                    )
                );
                let name = facts.full_name.split_once('.').unwrap().1;
                for kind in ["Record", "RecordSet", "RecordKey"] {
                    assert!(xdto.contains(&format!(
                        "<objectType name=\"InformationRegister{kind}.{name}\">"
                    )));
                }
            }
            recorder_ids.sort_unstable();
            let actual = owner.as_list().unwrap()[1].as_list().unwrap();
            assert_eq!(
                actual[0].as_atom().unwrap().parse::<usize>().unwrap(),
                recorder_ids.len()
            );
            if !recorder_ids.is_empty() {
                let recorder = descriptor_names(&input, "Document")
                    .into_iter()
                    .find(|id| {
                        stored_names(&input, "Document", id).full_name == "Document.CovRsRecorder"
                    })
                    .unwrap();
                for (record, id) in actual[1..].chunks_exact(3).zip(recorder_ids) {
                    assert_eq!(record[0].as_atom(), Some(id));
                    assert_eq!(record[1].as_atom(), Some("1"));
                    assert_eq!(record[2].as_atom(), Some(recorder.as_str()));
                }
            }
            if case == Case::Plain {
                assert_eq!(output.created_tables.len(), 1);
                assert_eq!(output.names.max, 55);
                assert_eq!(output.names.number_of(NIL_UUID, "Consts"), Some(55));
            }
            if matches!(case, Case::Types | Case::Complete) {
                assert!(xdto.contains("name=\"TypedValue\" type=\"xs:string\""));
                assert!(xdto.contains("name=\"Value\" type=\"xs:base64Binary\""));
                let id = descriptor_names(&input, "DefinedType")
                    .into_iter()
                    .next()
                    .unwrap();
                let ty = &stored_names(&input, "DefinedType", &id).types[0].type_id;
                assert!(
                    help.entries
                        .iter()
                        .any(|e| e.key == *ty && e.props.iter().any(|(id, _)| id == "23"))
                );
            }
        }
    }
    assert!(
        failures.is_empty(),
        "measured initial InformationRegister refused: {failures:?}"
    );
}

fn register_id(input: &BootstrapInput, name: &str) -> String {
    descriptor_names(input, "InformationRegister")
        .into_iter()
        .find(|id| {
            stored_names(input, "InformationRegister", id).full_name
                == format!("InformationRegister.{name}")
        })
        .unwrap()
}

fn alter(input: &mut BootstrapInput, id: &str, f: impl FnOnce(&mut Brace)) {
    let mut tree = parse_row_strict(&inflate(&input.staged_rows[id]).unwrap()).unwrap();
    f(&mut tree);
    input
        .staged_rows
        .insert(id.into(), deflate(&serialize_row(&tree)).unwrap());
}

fn slot<'a>(tree: &'a mut Brace, path: &[usize]) -> &'a mut Brace {
    path.iter()
        .fold(tree, |node, &index| &mut node.as_list_mut().unwrap()[index])
}

#[test]
fn initial_register_dormant_native_projection_keeps_original_stage_and_rejects_other_drift() {
    use ibcmd_metadata_model::metadata_model::types::{empty_string_value, undefined};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = cohort(profile, Case::Complete);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let control = plan(&input, &opts).unwrap();
        let mut staged = input.clone();
        let mut changed = Vec::new();
        for name in [
            "CovNetworkOptions",
            "CovDefinedResourceTemplate",
            "CovResourceStorageTemplate",
        ] {
            let id = register_id(&staged, name);
            alter(&mut staged, &id, |tree| {
                let fill = slot(tree, &[3, 2, 0, 1, 19]);
                assert_eq!(*fill, undefined());
                *fill = empty_string_value();
            });
            changed.push(id);
        }
        let filter_id = register_id(&staged, "CovMainFilterOnPeriod_true");
        alter(&mut staged, &filter_id, |tree| {
            let flag = slot(tree, &[1, 23]);
            assert_eq!(*flag, Brace::flag(false));
            *flag = Brace::flag(true);
        });
        let preimage = staged.staged_rows.clone();
        let actual = plan(&staged, &opts).unwrap();
        assert_eq!(staged.staged_rows, preimage);
        assert_eq!(actual.schema.to_text(), control.schema.to_text());
        assert_eq!(actual.names.to_text(), control.names.to_text());
        assert_eq!(actual.created_tables, control.created_tables);
        for key in ibcmd_restructure::service_cache::CACHE_ORDER {
            assert_eq!(
                cache(&actual, key),
                cache(&control, key),
                "{profile:?}/{key}"
            );
        }
        for (id, path, invalid) in [
            (
                &changed[0],
                &[3, 2, 0, 1, 19][..],
                Brace::list(vec![Brace::str("S"), Brace::str(""), Brace::num(99)]),
            ),
            (&filter_id, &[1, 23][..], Brace::num(2)),
            (&changed[0], &[1, 0][..], Brace::num(999)),
        ] {
            let mut corrupt = staged.clone();
            alter(&mut corrupt, id, |tree| *slot(tree, path) = invalid);
            assert!(plan(&corrupt, &opts).is_err(), "{profile:?}/{path:?}");
        }
    }
}

#[test]
fn unmeasured_register_mutations_fail_closed_before_any_plan() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = cohort(profile, Case::Plain);
        let id = register_id(&input, "CovTemplate");
        assert!(plan(&input, &opts).is_ok());
        for (path, value) in [
            (&[4, 2, 0, 2][..], Brace::flag(true)), // master dimension
            (&[4, 2, 0, 4][..], Brace::num(1)),     // indexed dimension
            (&[1, 19][..], Brace::num(1)),          // missing recorder
            (
                &[1, 1][..],
                Brace::uuid("07a69271-b204-40d7-842e-a5ce48c0c9bc"),
            ), // reserved generated type
            (
                &[4, 2, 0, 1, 1, 2][..],
                Brace::list(vec![
                    Brace::str("Pattern"),
                    Brace::list(vec![Brace::str("S"), Brace::num(0), Brace::num(1)]),
                ]),
            ), // unlimited dimension
        ] {
            let mut bad = input.clone();
            alter(&mut bad, &id, |row| *slot(row, path) = value);
            assert!(plan(&bad, &opts).is_err(), "{profile:?}/{path:?}");
        }
        let mut no_dimension = input.clone();
        alter(&mut no_dimension, &id, |row| {
            let dims = slot(row, &[4]).as_list_mut().unwrap();
            dims.truncate(2);
            dims[1] = Brace::num(0);
        });
        assert!(plan(&no_dimension, &opts).is_err());
        let mut asset = input.clone();
        asset.staged_rows.insert(format!("{id}.13"), vec![1, 2, 3]);
        regenerate_versions(&mut asset);
        assert!(plan(&asset, &opts).is_err());
        let mut periodic_recorder = cohort(profile, Case::Recorders);
        let id = register_id(&periodic_recorder, "CovRsBeta");
        alter(&mut periodic_recorder, &id, |row| {
            *slot(row, &[1, 18]) = Brace::num(4)
        });
        assert!(plan(&periodic_recorder, &opts).is_err());
    }
}

fn with_command(profile: BootstrapProfile, register_command: bool, mixed: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        None,
        false,
        None,
        SourceAdditions {
            register_command,
            information_registers: Some(Case::Types),
            commands: mixed.then_some(commands::Case::GroupsAndCommands),
            ..Default::default()
        },
    )
    .0
}

const COMMAND: &str = "7e6d9780-c73d-5a3f-aaa9-6033284b30ec";
const GROUP: &str = "cb50f5c0-8013-4262-93a2-f0db379d6b6b";

#[test]
fn register_command_has_typed_properties_without_physical_storage() {
    use ibcmd_restructure::service_cache::CACHE_E05C0074;
    use ibcmd_restructure_engine::si;

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for mixed in [false, true] {
            let control = plan(&with_command(profile, false, mixed), &opts).unwrap();
            let input = with_command(profile, true, mixed);
            let owner = register_id(&input, "CovNetworkOptions");
            let output = plan(&input, &opts).unwrap();
            assert_eq!(output.schema.to_text(), control.schema.to_text());
            assert_eq!(output.names, control.names);
            assert_eq!(output.created_tables, control.created_tables);
            assert_eq!(output.initial_rows, control.initial_rows);
            assert_eq!(output.files, control.files);
            assert_eq!(output.asset_rows, control.asset_rows);
            let other = |p: &BootstrapPlan| {
                p.params
                    .iter()
                    .filter(|r| {
                        r.name.ends_with(".si")
                            && r.name != CACHE_E05C0074
                            && r.name != rows::REGISTRY
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert_eq!(other(&output), other(&control));
            let reg = cache(&output, rows::REGISTRY);
            let after = si::parse(&reg).unwrap();
            let before = si::parse(&cache(&control, rows::REGISTRY)).unwrap();
            let peers = |s: &si::SiMain| {
                s.records
                    .iter()
                    .filter(|r| r.uuid != COMMAND)
                    .map(|r| {
                        (
                            r.uuid.clone(),
                            r.parent.clone(),
                            s.classes[r.kind].clone(),
                            r.name.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(peers(&after), peers(&before));
            assert_eq!(after.records.len(), before.records.len() + 1);
            let pos = after.index_of(COMMAND).unwrap();
            let command = &after.records[pos];
            assert_eq!(after.subtree_end(after.index_of(&owner).unwrap()), pos + 1);
            assert_eq!(
                after.classes[command.kind],
                "b44ba719-945c-445c-8aab-1088fa4df16e"
            );
            assert_eq!(
                &reg[command.start..command.end],
                format!(
                    "{COMMAND},{owner},{},\"ProbeCommand\",\r\n{{1,0}},0,0",
                    command.kind
                )
                .as_bytes()
            );

            let mut properties = HelpProps::parse(&cache(&output, CACHE_E05C0074)).unwrap();
            let index = properties
                .entries
                .iter()
                .position(|p| p.key == COMMAND)
                .unwrap();
            let entry = properties.entries.remove(index);
            let parse = |v: &str| parse_row_strict(v.as_bytes()).unwrap();
            assert_eq!(
                entry.props,
                vec![
                    (
                        "0".to_owned(),
                        parse(&format!(
                            r##"{{"#",3f1668bb-0138-4e30-bfd7-f2112c568774,{{2,{COMMAND},078a6af8-d22c-4248-9c33-7e90075a3d2c}}}}"##
                        ))
                    ),
                    (
                        "3".to_owned(),
                        parse(
                            r##"{"#",e6f51714-91cb-4dce-94fe-90ae3e3e1ad1,{4,1,{0,6b322d7c-3fa2-437d-b311-fd70c4c7ed46},"",-1,-1,1,0,""}}"##
                        )
                    ),
                    (
                        "8".to_owned(),
                        parse(&format!(
                            r##"{{"#",63dda45f-7afe-460a-8044-603c19866864,{{1,{GROUP}}}}}"##
                        ))
                    ),
                ]
            );
            let control_props = HelpProps::parse(&cache(&control, CACHE_E05C0074)).unwrap();
            let by_key = |p: HelpProps| {
                p.entries
                    .into_iter()
                    .map(|r| (r.key, r.props))
                    .collect::<BTreeMap<_, _>>()
            };
            assert_eq!(properties.entries.len(), control_props.entries.len());
            assert_eq!(by_key(properties), by_key(control_props));
        }
    }
}

#[test]
fn register_command_refuses_unbound_group_alias_or_asset() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = with_command(profile, true, false);
        let owner = register_id(&input, "CovNetworkOptions");
        let row = String::from_utf8(inflate(&input.staged_rows[&owner]).unwrap()).unwrap();
        for bad in [
            row.replace(GROUP, "5b5c29ee-395a-495c-a832-042436afa626"),
            row.replace(COMMAND, &owner),
        ] {
            assert_ne!(bad, row);
            let mut invalid = input.clone();
            invalid
                .staged_rows
                .insert(owner.clone(), deflate(bad.as_bytes()).unwrap());
            plan(&invalid, &opts).expect_err("invalid register command");
        }
        let mut extra = input;
        extra.staged_rows.insert(
            format!("{COMMAND}.2"),
            ibcmd_module_blob::pack_module_blob_bytes_base_free(initial_commands::MODULE, None)
                .unwrap()
                .blob,
        );
        regenerate_versions(&mut extra);
        plan(&extra, &opts).expect_err("unmeasured owned command module");
    }
}

#[test]
fn owned_command_follows_groups_in_a_shared_service_bucket() {
    use ibcmd_restructure::service_cache::CACHE_E05C0074;

    // The three Data1 values share the same low six bits. With 23 entries
    // the native map visits this bucket in reverse insertion order.
    const OWNED: &str = "7e6d97a4-c73d-5a3f-aaa9-6033284b30ec";
    const CATEGORY: &str = "94ff2e64-5f34-5c75-858c-d9ec1fdfabac";
    const COMMON: &str = "dab8eda4-527c-58b9-aa00-13c4e912330a";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = with_command(profile, true, true);
        let owner = register_id(&input, "CovNetworkOptions");
        let row = String::from_utf8(inflate(&input.staged_rows[&owner]).unwrap()).unwrap();
        assert!(row.contains(COMMAND));
        input.staged_rows.insert(
            owner,
            deflate(row.replace(COMMAND, OWNED).as_bytes()).unwrap(),
        );
        let output = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let values = HelpProps::parse(&cache(&output, CACHE_E05C0074)).unwrap();
        assert_eq!(values.entries.len(), 23);
        let keys = values
            .entries
            .iter()
            .map(|e| e.key.as_str())
            .collect::<Vec<_>>();
        assert!(
            keys.windows(3)
                .any(|window| window == [OWNED, CATEGORY, COMMON]),
            "{keys:?}"
        );
    }
}

#[test]
fn register_command_preserves_coded_picture_in_typed_properties() {
    use ibcmd_restructure::service_cache::CACHE_E05C0074;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = with_command(profile, true, false);
        let owner = register_id(&input, "CovNetworkOptions");
        let row = String::from_utf8(inflate(&input.staged_rows[&owner]).unwrap()).unwrap();
        let source = "{0,6b322d7c-3fa2-437d-b311-fd70c4c7ed46}";
        assert_eq!(row.matches(source).count(), 1);
        for code in [-12, -1400, -700] {
            let mut staged = input.clone();
            let changed = row.replace(source, &format!("{{{code}}}"));
            staged
                .staged_rows
                .insert(owner.clone(), deflate(changed.as_bytes()).unwrap());
            let output = plan(
                &staged,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let properties = HelpProps::parse(&cache(&output, CACHE_E05C0074)).unwrap();
            let command = properties
                .entries
                .iter()
                .find(|e| e.key == COMMAND)
                .unwrap();
            let (_, value) = command.props.iter().find(|(k, _)| k == "3").unwrap();
            let expected = format!(
                r##"{{"#",e6f51714-91cb-4dce-94fe-90ae3e3e1ad1,{{4,1,{{{code}}},"",-1,-1,1,0,""}}}}"##
            );
            assert_eq!(value, &parse_row_strict(expected.as_bytes()).unwrap());
        }
    }
}

pub(super) fn append_option(
    profile: BootstrapProfile,
    source: &std::path::Path,
    fixtures: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let version = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let relative = "FunctionalOptions/CovNetworkOption.xml";
    let path = fixtures
        .join("../1c-fixtures/coverage")
        .join(version)
        .join("combined/native")
        .join(relative);
    let mut xml = std::fs::read_to_string(path).unwrap();
    let from = xml.find("<Content>").unwrap();
    let end = xml.find("</Content>").unwrap();
    xml.replace_range(
        from..end,
        "<Content><xr:Object>Catalog.CovTemplate</xr:Object>",
    );
    files.push((source.join(relative), Arc::new(xml.into_bytes())));
    *configuration = String::from_utf8(std::mem::take(configuration))
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<FunctionalOption>CovNetworkOption</FunctionalOption></ChildObjects>",
        )
        .into_bytes();
}

#[test]
fn functional_option_binds_only_the_registered_boolean_resource() {
    check_option_targets(None);
}

#[test]
fn shared_processor_attributes_do_not_hide_unrelated_option_targets() {
    check_option_targets(Some("СвойПериод"));
}

fn check_option_targets(processor_pair: Option<&'static str>) {
    use ibcmd_restructure::service_cache::CACHE_CF8B5E0F;
    const OPTION: &str = "45eb52be-d3c4-56fe-a34d-afff4a0ac89d";
    const RESOURCE: &str = "353c48bd-9df5-55d0-87d6-676e6a77ba81";
    const DIMENSION: &str = "212ce815-677b-5240-ace6-fb80ccefde6e";
    const BINARY_RESOURCE: &str = "8d6391a7-fadf-5d60-bdaf-2c083e4825b7";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = |register_option| {
            source_with_additions(
                profile,
                false,
                Some(1),
                false,
                None,
                SourceAdditions {
                    register_option,
                    processor_pair,
                    register_command: true,
                    information_registers: Some(Case::Types),
                    ..Default::default()
                },
            )
            .0
        };
        let source = input(true);
        let control = plan(&input(false), &opts).unwrap();
        let result = plan(&source, &opts)
            .expect("Boolean register resource is the declared option location");
        assert_eq!(result.created_tables, control.created_tables);
        assert_eq!(result.initial_rows, control.initial_rows);
        assert_eq!(result.schema.to_text(), control.schema.to_text());
        assert_eq!(result.names, control.names);
        let catalog = descriptor_names(&source, "Catalog").remove(0);
        assert_eq!(
            cache(&result, CACHE_CF8B5E0F),
            serialize_row(&Brace::List(vec![
                Brace::num(0),
                Brace::List(vec![
                    Brace::num(1),
                    Brace::atom(&catalog),
                    Brace::num(1),
                    Brace::atom(OPTION)
                ]),
            ]))
        );
        let option = String::from_utf8(inflate(&source.staged_rows[OPTION]).unwrap()).unwrap();
        assert_eq!(option.matches(RESOURCE).count(), 1);
        if processor_pair.is_some() {
            let mut ambiguous = source.clone();
            let shared = Uuid::from_u128(nonpersistent::OWN_TEXT).to_string();
            let changed = option.replace(&catalog, &shared);
            assert_ne!(changed, option);
            ambiguous
                .staged_rows
                .insert(OPTION.into(), deflate(changed.as_bytes()).unwrap());
            regenerate_versions(&mut ambiguous);
            plan(&ambiguous, &opts)
                .expect_err("functional option cannot select an ambiguous attribute");
        }
        for id in [DIMENSION, BINARY_RESOURCE, COMMAND, NIL_UUID] {
            let mut changed = source.clone();
            changed.staged_rows.insert(
                OPTION.into(),
                deflate(option.replace(RESOURCE, id).as_bytes()).unwrap(),
            );
            let error = plan(&changed, &opts).expect_err("invalid store");
            if id == DIMENSION {
                assert!(
                    format!("{error:#}")
                        .contains("functional option location has no represented physical store"),
                    "{error:#}"
                );
            }
            if id == BINARY_RESOURCE {
                assert!(
                    format!("{error:#}").contains("functional option requires a boolean store"),
                    "{error:#}"
                );
            }
        }
    }
}
