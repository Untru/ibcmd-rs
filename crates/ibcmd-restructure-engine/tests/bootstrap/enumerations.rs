use super::*;

pub(super) fn extend_coverage(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let corpus = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2342/enums",
        BootstrapProfile::Platform85 => "8.5.1.1529/combined",
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{corpus}/native/Enums"
    ));
    let mut paths = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    paths.sort();
    let mut children = String::new();
    for path in paths
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
    {
        let name = path.file_stem().unwrap().to_str().unwrap();
        files.push((
            source.join(format!("Enums/{name}.xml")),
            Arc::new(std::fs::read(&path).unwrap()),
        ));
        children.push_str(&format!("<Enum>{name}</Enum>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn initial_enum_reuses_all_public_coverage_property_and_color_variants() {
    for (profile, count) in [
        (BootstrapProfile::Platform83, 6),
        (BootstrapProfile::Platform85, 7),
    ] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                enumerations: true,
                coverage_enumerations: true,
                common_form: true,
                owned_forms: true,
                common_resources: Some(common_resources::Case::Mixed),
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
        assert_eq!(result.initial_rows.len(), count);
        assert_eq!(
            result
                .created_tables
                .iter()
                .filter(|table| table.name.starts_with("_Enum"))
                .count(),
            count
        );
        assert_eq!(
            result
                .params
                .iter()
                .filter(|row| row.name.ends_with(".si"))
                .count(),
            16
        );
    }
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let corpus = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2342/enums",
        BootstrapProfile::Platform85 => "8.5.1.1529/combined",
    };
    let template = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
        format!("../../tests/fixtures/1c-fixtures/coverage/{corpus}/native/Enums/CovTemplate.xml"),
    ))
    .unwrap();
    let doc =
        ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(template.as_bytes()).unwrap();
    let original = doc.object().unwrap().attr("uuid").unwrap();
    for (index, name) in ["GeneratedEmpty", "GeneratedValues"]
        .into_iter()
        .enumerate()
    {
        let id = Uuid::from_u128(0xa000 + index as u128).to_string();
        let mut xml = template.replace(original, &id).replace("CovTemplate", name);
        for (offset, node) in doc
            .object()
            .unwrap()
            .child("InternalInfo")
            .unwrap()
            .children
            .iter()
            .flat_map(|generated| generated.children.iter())
            .enumerate()
        {
            xml = xml.replace(
                &node.text,
                &Uuid::from_u128(0xb000 + index as u128 * 0x100 + offset as u128).to_string(),
            );
        }
        if index > 0 {
            let mut values = String::new();
            for (name, id) in [("Третий", 0xc003), ("Первый", 0xc001), ("Второй", 0xc002)]
            {
                values.push_str(&format!("<EnumValue uuid=\"{}\"><Properties><Name>{name}</Name><Synonym/><Comment/>{}</Properties></EnumValue>",
                    Uuid::from_u128(id), if profile == BootstrapProfile::Platform85 { "<Color>pal:Red</Color>" } else { "" }));
            }
            xml = xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{values}</ChildObjects>"),
            );
            xml = xml
                .replace("<Explanation/>", "<Explanation><v8:item><v8:lang>en</v8:lang><v8:content>Generated explanation</v8:content></v8:item></Explanation>")
                .replace("<UseStandardCommands>false", "<UseStandardCommands>true")
                .replace("<QuickChoice>true", "<QuickChoice>false");
        }
        files.push((
            source.join(format!("Enums/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<Enum>GeneratedEmpty</Enum><Enum>GeneratedValues</Enum></ChildObjects>",
        )
        .into_bytes();
}

fn generated(profile: BootstrapProfile, mixed: bool) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        MemberSource {
            enumerations: true,
            own_attributes: mixed,
            line_length: mixed.then_some(5),
            common_form: mixed,
            owned_forms: mixed,
            common_resources: mixed.then_some(common_resources::Case::Mixed),
            ..Default::default()
        },
    )
}

#[test]
fn initial_enums_bind_empty_and_descriptor_ordered_typed_rows() {
    let mut refusals = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let input = generated(profile, mixed);
            let before = input.staged_rows.clone();
            let result = match plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            ) {
                Ok(result) => result,
                Err(error) => {
                    refusals.push(format!("{profile:?} mixed={mixed}: {error:#}"));
                    continue;
                }
            };
            assert_eq!(before, input.staged_rows);
            assert_eq!(result.initial_rows.len(), 2);
            let roots = if mixed { 55 } else { 53 };
            for (index, group) in result.initial_rows.iter().enumerate() {
                assert_eq!(group.table(), format!("_Enum{}", roots + index));
                let definition = result
                    .created_tables
                    .iter()
                    .find(|table| table.name == group.table())
                    .unwrap();
                group.validate(definition).unwrap();
                if index == 0 {
                    assert!(group.rows().is_empty());
                } else {
                    let ids = [0xc003, 0xc001, 0xc002].map(|id| *Uuid::from_u128(id).as_bytes());
                    assert_eq!(
                        *group,
                        ibcmd_restructure::initial::enumeration((roots + index) as u64, &ids)
                            .unwrap()
                            .records
                    );
                }
            }
            let registry = result
                .params
                .iter()
                .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                .unwrap();
            let registry =
                ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
            let at = registry
                .records
                .iter()
                .position(|record| record.name == "GeneratedValues")
                .unwrap();
            assert_eq!(
                registry.records[at + 1..at + 4]
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<Vec<_>>(),
                ["Третий", "Первый", "Второй"]
            );
            assert!(
                registry.records[at + 1..at + 4]
                    .iter()
                    .all(|row| row.parent == registry.records[at].uuid)
            );
            assert_eq!(
                result
                    .params
                    .iter()
                    .filter(|row| row.name.ends_with(".si"))
                    .count(),
                16
            );
        }
    }
    assert!(refusals.is_empty(), "{}", refusals.join("; "));
}

fn changed_value(
    input: &mut BootstrapInput,
    change: impl FnOnce(&mut Vec<ibcmd_restructure::brace::Brace>),
) {
    changed_value_at(input, 0xa001, change);
}

fn changed_value_at(
    input: &mut BootstrapInput,
    owner: u128,
    change: impl FnOnce(&mut Vec<ibcmd_restructure::brace::Brace>),
) {
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict},
        descriptor::{Coll, layout},
    };
    let id = Uuid::from_u128(owner).to_string();
    let mut tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
    let class = layout("Enum")
        .unwrap()
        .collections
        .iter()
        .find(|(_, content)| matches!(content, Coll::EnumValues))
        .unwrap()
        .0;
    let Brace::List(root) = &mut tree else {
        panic!()
    };
    let fields = root
        .iter_mut()
        .filter_map(|node| {
            if let Brace::List(fields) = node {
                Some(fields)
            } else {
                None
            }
        })
        .find(|fields| fields.first().and_then(Brace::as_atom) == Some(class))
        .unwrap();
    change(fields);
    input.staged_rows.insert(
        id,
        deflate(ibcmd_restructure::brace::serialize_row(&tree).as_slice()).unwrap(),
    );
}

#[test]
fn existing_enum_reorder_matches_independent_initial_projections() {
    use ibcmd_restructure::service_cache::rows;
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingEnumOrderInput, project_existing_enum_order,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let before = generated(profile, mixed);
            let mut after = before.clone();
            changed_value(&mut after, |fields| fields[2..].rotate_left(1));
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let initial = plan(&before, &opts).unwrap();
            let reordered = plan(&after, &opts).unwrap();
            assert_eq!(initial.schema, reordered.schema);
            assert_eq!(initial.names, reordered.names);
            let params = initial
                .params
                .iter()
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>();
            let input = ExistingEnumOrderInput {
                before: &before.staged_rows,
                effective: &after.staged_rows,
                params: &params,
                schema: &initial.schema,
                profile,
            };
            let projection = project_existing_enum_order(&input).unwrap();
            assert_eq!(projection.tables.len(), 1);
            let transition = &projection.tables[0];
            assert_eq!(
                transition.before,
                *initial
                    .initial_rows
                    .iter()
                    .find(|g| g.table() == transition.before.table())
                    .unwrap()
            );
            assert_eq!(
                transition.after,
                *reordered
                    .initial_rows
                    .iter()
                    .find(|g| g.table() == transition.after.table())
                    .unwrap()
            );
            assert_eq!(projection.params.len(), 2);
            for name in [rows::REGISTRY, rows::XDTO] {
                let projected = projection.params.iter().find(|r| r.name == name).unwrap();
                let expected = reordered.params.iter().find(|r| r.name == name).unwrap();
                assert_eq!(
                    inflate(&projected.bytes).unwrap(),
                    inflate(&expected.bytes).unwrap(),
                    "{profile:?} mixed={mixed}: {name}"
                );
                let mut stale = params.clone();
                stale.insert(name.into(), expected.bytes.clone());
                assert!(
                    project_existing_enum_order(&ExistingEnumOrderInput {
                        params: &stale,
                        ..input
                    })
                    .is_err(),
                    "stale {name}"
                );
            }
            let next_params = reordered
                .params
                .iter()
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>();
            let inverse = project_existing_enum_order(&ExistingEnumOrderInput {
                before: &after.staged_rows,
                effective: &before.staged_rows,
                params: &next_params,
                ..input
            })
            .unwrap();
            assert_eq!(inverse.tables[0].after, transition.before);
            for service in inverse.params {
                assert_eq!(
                    inflate(&service.bytes).unwrap(),
                    inflate(&params[&service.name]).unwrap()
                );
            }
        }
    }
}

#[test]
fn existing_enum_removal_matches_independent_initial_projections() {
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        service_cache::rows,
    };
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingEnumOrderInput, project_existing_enum_order,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let before = generated(profile, mixed);
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let initial = plan(&before, &opts).unwrap();
            let params = initial
                .params
                .iter()
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>();
            for (all, add) in [(false, false), (true, false), (false, true)] {
                let mut after = before.clone();
                changed_value(&mut after, |fields| {
                    if all {
                        fields.truncate(2);
                        fields[1] = Brace::Atom("0".into());
                    } else {
                        let removed = fields.remove(3);
                        fields[1] = Brace::Atom("2".into());
                        fields[2..].reverse();
                        if add {
                            let serialized = String::from_utf8(serialize_row(&removed)).unwrap();
                            let fresh = serialized
                                .replace(
                                    &Uuid::from_u128(0xc001).to_string(),
                                    &Uuid::from_u128(0xc006).to_string(),
                                )
                                .replace("Первый", "Новый");
                            fields.insert(3, parse_row_strict(fresh.as_bytes()).unwrap());
                            fields[1] = Brace::Atom("3".into());
                        }
                    }
                });
                let expected = plan(&after, &opts).unwrap();
                assert_eq!(initial.schema, expected.schema);
                assert_eq!(initial.names, expected.names);
                let projection = project_existing_enum_order(&ExistingEnumOrderInput {
                    before: &before.staged_rows,
                    effective: &after.staged_rows,
                    params: &params,
                    schema: &initial.schema,
                    profile,
                })
                .unwrap();
                let [transition] = projection.tables.as_slice() else {
                    panic!("one expected Enum transition")
                };
                assert_eq!(
                    &transition.after,
                    expected
                        .initial_rows
                        .iter()
                        .find(|r| r.table() == transition.after.table())
                        .unwrap()
                );
                let (old, new) = transition.ordinal_maps().unwrap();
                assert_eq!(
                    new.keys().filter(|id| !old.contains_key(*id)).count(),
                    usize::from(add)
                );
                assert_eq!(
                    transition.removed_references().unwrap().len(),
                    if all { 3 } else { 1 }
                );
                for name in [rows::REGISTRY, rows::XDTO] {
                    let actual = projection.params.iter().find(|r| r.name == name).unwrap();
                    let rebuilt = expected.params.iter().find(|r| r.name == name).unwrap();
                    assert_eq!(
                        inflate(&actual.bytes).unwrap(),
                        inflate(&rebuilt.bytes).unwrap(),
                        "{profile:?} mixed={mixed} all={all} add={add}: {name}"
                    );
                }
            }
        }
    }
}

#[test]
fn existing_enum_addition_matches_independent_initial_projections() {
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        service_cache::rows,
    };
    use ibcmd_restructure_engine::restructure::bootstrap::{
        ExistingEnumOrderInput, project_existing_enum_order,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let before = generated(profile, mixed);
            let mut after = before.clone();
            changed_value(&mut after, |fields| {
                let serialized = String::from_utf8(serialize_row(&fields[2])).unwrap();
                let added = serialized
                    .replace(
                        &Uuid::from_u128(0xc003).to_string(),
                        &Uuid::from_u128(0xc004).to_string(),
                    )
                    .replace("Третий", "Четвертый");
                assert_ne!(serialized, added);
                fields[1] = Brace::Atom("4".into());
                fields[2..].rotate_left(1);
                fields.insert(3, parse_row_strict(added.as_bytes()).unwrap());
            });
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let initial = plan(&before, &opts).unwrap();
            let expected = plan(&after, &opts).unwrap();
            assert_eq!(initial.schema, expected.schema);
            assert_eq!(initial.names, expected.names);
            let params = initial
                .params
                .iter()
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>();
            let input = ExistingEnumOrderInput {
                before: &before.staged_rows,
                effective: &after.staged_rows,
                params: &params,
                schema: &initial.schema,
                profile,
            };
            let projection = project_existing_enum_order(&input).unwrap();
            let [transition] = projection.tables.as_slice() else {
                panic!("expected one Enum transition")
            };
            assert_eq!(transition.before.rows().len(), 3);
            assert_eq!(transition.after.rows().len(), 4);
            assert_eq!(
                &transition.after,
                expected
                    .initial_rows
                    .iter()
                    .find(|g| g.table() == transition.after.table())
                    .unwrap()
            );
            let (old, new) = transition.ordinal_maps().unwrap();
            assert!(old.keys().all(|id| new.contains_key(id)));
            for name in [rows::REGISTRY, rows::XDTO] {
                let projected = projection.params.iter().find(|r| r.name == name).unwrap();
                let rebuilt = expected.params.iter().find(|r| r.name == name).unwrap();
                assert_eq!(
                    inflate(&projected.bytes).unwrap(),
                    inflate(&rebuilt.bytes).unwrap(),
                    "{profile:?} mixed={mixed}: {name}"
                );
            }
            let mut alias = after.clone();
            changed_value(&mut alias, |fields| {
                let member = &mut fields[3];
                let data = String::from_utf8(serialize_row(member)).unwrap();
                *member = parse_row_strict(
                    data.replace(
                        &Uuid::from_u128(0xc004).to_string(),
                        &Uuid::from_u128(0xa000).to_string(),
                    )
                    .as_bytes(),
                )
                .unwrap();
            });
            assert!(
                project_existing_enum_order(&ExistingEnumOrderInput {
                    effective: &alias.staged_rows,
                    ..input
                })
                .is_err()
            );
            // First value in a previously empty owner introduces a class if
            // it was not used before, and must preserve later owner records.
            let mut empty = before.clone();
            let mut donor = None;
            changed_value(&mut empty, |fields| {
                donor = Some(fields[2].clone());
            });
            let data = String::from_utf8(serialize_row(&donor.unwrap())).unwrap();
            let member = parse_row_strict(
                data.replace(
                    &Uuid::from_u128(0xc003).to_string(),
                    &Uuid::from_u128(0xc005).to_string(),
                )
                .replace("Третий", "Новый")
                .as_bytes(),
            )
            .unwrap();
            changed_value_at(&mut empty, 0xa000, |fields| {
                fields[1] = Brace::Atom("1".into());
                fields.push(member);
            });
            let empty_expected = plan(&empty, &opts).unwrap();
            let empty_projection = project_existing_enum_order(&ExistingEnumOrderInput {
                effective: &empty.staged_rows,
                ..input
            })
            .unwrap();
            assert_eq!(empty_projection.tables[0].before.rows().len(), 0);
            assert_eq!(empty_projection.tables[0].after.rows().len(), 1);
            for name in [rows::REGISTRY, rows::XDTO] {
                let projected = empty_projection
                    .params
                    .iter()
                    .find(|r| r.name == name)
                    .unwrap();
                let rebuilt = empty_expected
                    .params
                    .iter()
                    .find(|r| r.name == name)
                    .unwrap();
                assert_eq!(
                    inflate(&projected.bytes).unwrap(),
                    inflate(&rebuilt.bytes).unwrap(),
                    "empty {profile:?} mixed={mixed}: {name}"
                );
            }
        }
    }
}

#[test]
fn initial_enum_values_preserve_native_non_identifier_names() {
    use ibcmd_restructure::{brace::Brace, service_cache::rows};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = generated(profile, true);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let before = plan(&input, &opts).unwrap();
        let registry = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            inflate(
                &plan
                    .params
                    .iter()
                    .find(|row| row.name == rows::REGISTRY)
                    .unwrap()
                    .bytes,
            )
            .unwrap()
        };
        let old = registry(&before);
        let parsed = ibcmd_restructure_engine::si::parse(&old).unwrap();
        let parent = Uuid::from_u128(0xa001).to_string();
        let first = parsed
            .records
            .iter()
            .find(|record| record.parent == parent)
            .unwrap();
        for name in ["Value.Dot", "1Value", "Value#Tag", "Value With Space"] {
            let mut candidate = input.clone();
            changed_value(&mut candidate, |fields| {
                let Brace::List(value) = &mut fields[2] else {
                    unreachable!()
                };
                let Brace::List(record) = &mut value[0] else {
                    unreachable!()
                };
                let Brace::List(header) = &mut record[1] else {
                    unreachable!()
                };
                header[2] = Brace::str(name);
            });
            let after = plan(&candidate, &opts).unwrap();
            assert_eq!(after.schema.to_text(), before.schema.to_text());
            assert_eq!(after.names, before.names);
            assert_eq!(after.initial_rows, before.initial_rows);
            let text = String::from_utf8(old[first.start..first.end].to_vec()).unwrap();
            let mut expected = old.clone();
            expected.splice(
                first.start..first.end,
                text.replacen(&format!("\"{}\"", first.name), &format!("\"{name}\""), 1)
                    .into_bytes(),
            );
            assert_eq!(registry(&after), expected);
        }
    }
}

#[test]
fn initial_enum_rejects_incomplete_or_aliased_children_before_returning_plan() {
    use ibcmd_restructure::brace::Brace;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for case in 0..9 {
            let mut input = generated(profile, true);
            changed_value(&mut input, |fields| match case {
                0 => fields[1] = Brace::num(99),
                1 => {
                    let last = fields.last().unwrap().clone();
                    fields.push(last);
                    fields[1] = Brace::num(4);
                }
                2 => {
                    let Brace::List(value) = &mut fields[2] else {
                        panic!()
                    };
                    value.push(Brace::num(0));
                }
                3 => {
                    let Brace::List(value) = &mut fields[2] else {
                        panic!()
                    };
                    value[1] = Brace::num(1);
                }
                4 => {
                    let Brace::List(value) = &mut fields[2] else {
                        panic!()
                    };
                    let Brace::List(record) = &mut value[0] else {
                        panic!()
                    };
                    record.push(Brace::num(0));
                }
                5 => {
                    fields[0] = Brace::uuid(&Uuid::from_u128(0xff00).to_string());
                }
                6..=8 => {
                    let Brace::List(value) = &mut fields[2] else {
                        panic!()
                    };
                    let Brace::List(record) = &mut value[0] else {
                        panic!()
                    };
                    let Brace::List(header) = &mut record[1] else {
                        panic!()
                    };
                    match case {
                        // A dot is a native-admitted stored EnumValue name;
                        // the invalid-source-name probe must use a real path
                        // separator rather than an invented BSL restriction.
                        6 => header[2] = Brace::str("Bad/Name"),
                        7 => header[5] = Brace::num(999),
                        _ => {
                            let Brace::List(identity) = &mut header[1] else {
                                panic!()
                            };
                            identity[2] = Brace::nil_uuid();
                        }
                    }
                }
                _ => unreachable!(),
            });
            let before = input.staged_rows.clone();
            assert!(
                plan(
                    &input,
                    &BootstrapOptions {
                        profile,
                        ..options()
                    }
                )
                .is_err(),
                "{profile:?} corrupt case {case}"
            );
            assert_eq!(before, input.staged_rows);
        }
    }
}

#[test]
fn initial_enum_rejects_unrepresented_assets() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = generated(profile, false);
        input.staged_rows.insert(
            format!("{}.unknown", Uuid::from_u128(0xa001)),
            deflate(b"0").unwrap(),
        );
        regenerate_versions(&mut input);
        assert!(
            plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                }
            )
            .is_err()
        );
    }
}

#[test]
fn initial_enum_generated_identities_cannot_alias_other_owners_or_metadata() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for replacement in [0xb000, 0xa000, 0xc003] {
            let mut input = generated(profile, true);
            let id = Uuid::from_u128(0xa001).to_string();
            let plain = String::from_utf8(inflate(&input.staged_rows[&id]).unwrap())
                .unwrap()
                .replace(
                    &Uuid::from_u128(0xb100).to_string(),
                    &Uuid::from_u128(replacement).to_string(),
                );
            input
                .staged_rows
                .insert(id, deflate(plain.as_bytes()).unwrap());
            if plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .is_ok()
            {
                accepted.push(format!("{profile:?} {replacement:x}"));
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "aliased generated identities were accepted: {accepted:?}"
    );
}

#[test]
fn initial_enum_generated_identities_require_wire_uuid_spelling() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for identity in [0xb100, 0xb101] {
            let valid = Uuid::from_u128(identity);
            for replacement in [valid.simple().to_string(), valid.urn().to_string()] {
                let mut input = generated(profile, true);
                let id = Uuid::from_u128(0xa001).to_string();
                let plain = String::from_utf8(inflate(&input.staged_rows[&id]).unwrap())
                    .unwrap()
                    .replace(&valid.to_string(), &replacement);
                input
                    .staged_rows
                    .insert(id, deflate(plain.as_bytes()).unwrap());
                if plan(
                    &input,
                    &BootstrapOptions {
                        profile,
                        ..options()
                    },
                )
                .is_ok()
                {
                    accepted.push(format!("{profile:?}: {replacement}"));
                }
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "invalid wire identities accepted: {accepted:?}"
    );
}

#[test]
fn initial_enum_value_revision_and_colors_are_bound_to_configuration_compatibility() {
    use ibcmd_restructure::brace::Brace;
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for case in 0..6 {
            let mut input = generated(profile, false);
            changed_value(&mut input, |fields| {
                let Brace::List(value) = &mut fields[2] else {
                    panic!()
                };
                let Brace::List(record) = &mut value[0] else {
                    panic!()
                };
                if profile == BootstrapProfile::Platform83 {
                    record[0] = Brace::num(1);
                    record
                        .push(ibcmd_restructure::brace::parse_row_strict(b"{4,4,{2},5}").unwrap());
                }
                match case {
                    0 if profile == BootstrapProfile::Platform85 => {
                        record[0] = Brace::num(0);
                        record.pop();
                    }
                    0 => {}
                    1 | 2 => {
                        record[2] = ibcmd_restructure::brace::parse_row_strict(if case == 1 {
                            b"{4,4,{9},5}"
                        } else {
                            b"{4,4,{16},5}"
                        })
                        .unwrap()
                    }
                    3 => {
                        let Brace::List(color) = &mut record[2] else {
                            panic!()
                        };
                        color.push(Brace::num(0));
                    }
                    4 => {
                        record[2] =
                            ibcmd_restructure::brace::parse_row_strict(b"{4,4,{2},4}").unwrap()
                    }
                    _ => {
                        record[2] =
                            ibcmd_restructure::brace::parse_row_strict(b"{4,4,{2,3},5}").unwrap()
                    }
                }
            });
            if plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .is_ok()
            {
                accepted.push(format!("{profile:?}/{case}"));
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "unsupported value revisions/colors were accepted: {accepted:?}"
    );
}

#[test]
fn generated_legacy_enum_descriptors_keep_their_revision_on_the_85_reader() {
    // Writer-contract control, not a separately measured native85 legacy oracle.
    let input = generated(BootstrapProfile::Platform83, true);
    let result = plan(
        &input,
        &BootstrapOptions {
            profile: BootstrapProfile::Platform85,
            ..options()
        },
    )
    .unwrap();
    assert_eq!(result.initial_rows.len(), 2);
    assert_eq!(result.initial_rows[1].rows().len(), 3);
}

#[test]
fn initial_enum_binds_owned_managed_form_and_refuses_missing_descriptor_or_bundle() {
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        descriptor::{Coll, layout},
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = generated(profile, false);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let baseline = plan(&input, &opts).unwrap();
        let id = Uuid::from_u128(0xa001).to_string();
        let class = layout("Enum")
            .unwrap()
            .collections
            .iter()
            .find(|(_, content)| matches!(content, Coll::Forms))
            .unwrap()
            .0;
        let mut tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
        let Brace::List(root) = &mut tree else {
            panic!()
        };
        let fields = root
            .iter_mut()
            .filter_map(|node| {
                if let Brace::List(fields) = node {
                    Some(fields)
                } else {
                    None
                }
            })
            .find(|fields| fields.first().and_then(Brace::as_atom) == Some(class))
            .unwrap();
        fields[1] = Brace::num(1);
        fields.push(Brace::uuid(&Uuid::from_u128(0xd000).to_string()));
        input
            .staged_rows
            .insert(id.clone(), deflate(&serialize_row(&tree)).unwrap());
        let error = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("lists missing Form descriptor"));
        // A real managed descriptor is now supported by the generic owned
        // Form route, but an absent declared bundle must still refuse.
        let form = Uuid::from_u128(900000).to_string();
        let child = Uuid::from_u128(0xd000).to_string();
        let fixture = generated(profile, true);
        let plain = String::from_utf8(inflate(&fixture.staged_rows[&form]).unwrap()).unwrap();
        assert!(plain.contains(&form));
        input.staged_rows.insert(
            child.clone(),
            deflate(plain.replace(&form, &child).as_bytes()).unwrap(),
        );
        regenerate_versions(&mut input);
        let error = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains(&format!("owned Form {child} has no declared bundle")),
            "{profile:?}: {error:#}"
        );

        // The generated managed body has no Catalog-specific references;
        // bind that exact bundle to the declared Enum Form's identity.
        let body = format!("{child}.0");
        input.staged_rows.insert(
            body.clone(),
            fixture.staged_rows[&format!("{form}.0")].clone(),
        );
        regenerate_versions(&mut input);
        let applied = plan(&input, &opts).unwrap_or_else(|error| panic!("{profile:?}: {error:#}"));
        assert!(applied.asset_rows.contains(&body));
        assert_eq!(applied.created_tables, baseline.created_tables);
        let registry = applied
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
            .unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
        let record = &registry.records[registry.index_of(&child).unwrap()];
        assert_eq!(record.parent, id);
        assert_eq!(record.name, "OwnedManaged");
        assert_eq!(registry.classes[record.kind], class);
    }
}
