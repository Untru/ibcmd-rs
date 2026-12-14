use super::*;
use common_attribute_source::Mode;

#[test]
fn initial_separation_reports_only_verified_declared_metadata() {
    use ibcmd_restructure_engine::restructure::bootstrap::MissingSeparationPhysicalLifecycle;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, expected) in [
            (Mode::SeparationIndependent, "Independently"),
            (
                Mode::SeparationSimultaneous,
                "IndependentlyAndSimultaneously",
            ),
            (Mode::SeparationMissingUse, "no use SessionParameter"),
            (Mode::SeparationWrongValue, "value parameter type differs"),
            (Mode::SeparationWrongUse, "use parameter must have"),
        ] {
            let input = common_input(profile, mode, false);
            let before = input.clone();
            let error = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap_err();
            assert!(
                format!("{error:#}").contains(expected),
                "{profile:?}/{mode:?}: {error:#}"
            );
            let verified = error.downcast_ref::<MissingSeparationPhysicalLifecycle>();
            if matches!(
                mode,
                Mode::SeparationIndependent | Mode::SeparationSimultaneous
            ) {
                let declarations = &verified.expect("typed declared-only blocker").declarations;
                assert_eq!(declarations.len(), 1);
                assert_eq!(declarations[0].name, "CovTemplate");
                assert_eq!(declarations[0].mode.xml_name(), expected);
            } else {
                assert!(
                    verified.is_none(),
                    "invalid declaration cannot be reported as verified"
                );
            }
            assert_eq!(input.active_rows, before.active_rows);
            assert_eq!(input.staged_rows, before.staged_rows);
            assert_eq!(input.params, before.params);
            assert_eq!(input.files, before.files);
            assert_eq!(input.schema, before.schema);
        }
    }
}

#[test]
fn initial_separation_refuses_ambiguous_parameter_names_and_unclassified_indexing() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    use ibcmd_restructure_engine::restructure::bootstrap::MissingSeparationPhysicalLifecycle;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for (id, path, value, reason) in [
            (
                0x820011,
                vec![1, 1, 1, 2],
                Brace::str("declaredseparatorvalue"),
                "duplicate declared SessionParameter name",
            ),
            (
                0x820001,
                vec![1, 3],
                Brace::num(73),
                "unclassified data-separation indexing",
            ),
        ] {
            let mut input = common_input(profile, Mode::SeparationIndependent, false);
            let id = Uuid::from_u128(id).to_string();
            let mut tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
            let cell = path.iter().fold(&mut tree, |node, &index| {
                &mut node.as_list_mut().unwrap()[index]
            });
            *cell = value;
            input
                .staged_rows
                .insert(id, deflate(&serialize_row(&tree)).unwrap());
            let error = plan(&input, &opts).unwrap_err();
            assert!(
                error
                    .downcast_ref::<MissingSeparationPhysicalLifecycle>()
                    .is_none(),
                "unclassified declaration cannot be marked verified: {error:#}"
            );
            assert!(format!("{error:#}").contains(reason), "{error:#}");
        }
    }
}

#[test]
fn initial_separation_refuses_child_alias_of_configuration_identity() {
    use ibcmd_restructure::brace::parse_row_strict;
    use ibcmd_restructure_engine::restructure::{
        bootstrap::MissingSeparationPhysicalLifecycle, plan::configuration_uuid,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = common_input(profile, Mode::SeparationIndependent, false);
        let id = configuration_uuid(&input.staged_rows["root"]).unwrap();
        let plain = inflate(&input.staged_rows[&id]).unwrap();
        let facts =
            root::export::configuration_service_facts(&parse_row_strict(&plain).unwrap()).unwrap();
        let child = descriptor_names(&input, "Catalog").pop().unwrap();
        for reserved in [&facts.uuid, &facts.module_group_uuid] {
            let mut malformed = input.clone();
            let catalog = malformed.staged_rows.remove(&child).unwrap();
            malformed
                .staged_rows
                .entry(reserved.clone())
                .or_insert(catalog);
            let changed = String::from_utf8(plain.clone())
                .unwrap()
                .replace(&child, reserved);
            malformed
                .staged_rows
                .insert(id.clone(), deflate(changed.as_bytes()).unwrap());
            regenerate_versions(&mut malformed);
            let error = plan(
                &malformed,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap_err();
            assert!(
                error
                    .downcast_ref::<MissingSeparationPhysicalLifecycle>()
                    .is_none(),
                "{profile:?}: reserved root identity aliased by a child was marked verified: {error:#}"
            );
        }
    }
}

fn common_input(profile: BootstrapProfile, mode: Mode, members: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        Some(1),
        true,
        members.then_some(MemberSource {
            line_length: 5,
            full_types: false,
        }),
        SourceAdditions {
            common_attributes: Some(mode),
            ..Default::default()
        },
    )
    .0
}

#[test]
fn initial_common_attributes_require_native_xdto_property_names() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = common_input(profile, Mode::EscapedName, false);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = input.staged_rows.clone();
        assert!(
            format!("{:#}", plan(&input, &opts).unwrap_err()).contains("not an XML NCName"),
            "native rejects non-NCName XDTO property at apply"
        );
        assert_eq!(input.staged_rows, original);
        let valid = common_input(profile, Mode::ValidName, false);
        plan(&valid, &opts)
            .expect("native accepts Unicode NCNames with hyphens and interior periods");
        let collision = common_input(profile, Mode::Collision, false);
        let before = collision.staged_rows.clone();
        assert!(
            format!("{:#}", plan(&collision, &opts).unwrap_err())
                .contains("duplicate shared XDTO property")
        );
        assert_eq!(collision.staged_rows, before);
    }
}

#[test]
fn initial_common_attributes_refuse_unindexable_physical_key_components() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::UnlimitedIndex, Mode::StorageIndex] {
            let input = common_input(profile, mode, false);
            let before = input.staged_rows.clone();
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            assert!(
                plan(&input, &opts).is_err(),
                "native rejects indexed LOB common attributes"
            );
            assert_eq!(input.staged_rows, before);
        }
    }
}

#[test]
fn initial_common_attributes_resolve_use_maps_and_reference_patterns() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [
            Mode::Explicit,
            Mode::Exclude,
            Mode::PlainIndex,
            Mode::Reference,
            Mode::Composite,
            Mode::Separation,
        ] {
            let input = common_input(profile, mode, true);
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let planned = plan(&input, &opts);
            if matches!(mode, Mode::Separation) {
                assert!(format!("{:#}", planned.unwrap_err()).contains("data-separation"));
                continue;
            }
            let result = planned.unwrap();
            let number = result
                .names
                .number_of(&Uuid::from_u128(0x820001).to_string(), "Fld")
                .unwrap();
            let prefix = format!("_Fld{number}");
            let has_field = |kind: &str| {
                result
                    .created_tables
                    .iter()
                    .filter(|table| table.name.starts_with(kind) && !table.name.contains("_VT"))
                    .any(|table| {
                        table
                            .columns
                            .iter()
                            .any(|column| column.name.starts_with(&prefix))
                    })
            };
            assert_eq!(has_field("_Reference"), !matches!(mode, Mode::Exclude));
            assert_eq!(has_field("_Document"), !matches!(mode, Mode::Explicit));
            if matches!(mode, Mode::Reference | Mode::Composite) {
                let table = result
                    .created_tables
                    .iter()
                    .find(|table| {
                        table.name.starts_with("_Reference") && !table.name.contains("_VT")
                    })
                    .unwrap();
                let name = table.name.trim_start_matches('_');
                let entry = result
                    .schema
                    .named(name)
                    .unwrap()
                    .fields()
                    .unwrap()
                    .into_iter()
                    .find(|field| field.name == format!("Fld{number}"))
                    .unwrap();
                let reference = entry.types.iter().find(|part| part.tag == "R").unwrap();
                assert_eq!((reference.reference.as_str(), reference.k), (name, 3));
                if matches!(mode, Mode::Composite) {
                    assert_eq!(
                        entry
                            .types
                            .iter()
                            .map(|part| part.tag.as_str())
                            .collect::<Vec<_>>(),
                        vec!["E", "L", "R"]
                    );
                }
            }
            if matches!(mode, Mode::PlainIndex) {
                assert!(
                    result
                        .names
                        .number_of(&Uuid::from_u128(0x820001).to_string(), "ByField")
                        .is_some()
                );
            }
        }
    }
}

#[test]
fn initial_common_attributes_follow_physical_owner_first_use() {
    let mut refusals = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::Unused, Mode::Automatic, Mode::Indexed] {
            let input = common_input(profile, mode, true);
            let options = BootstrapOptions {
                profile,
                ..options()
            };
            let result = match plan(&input, &options) {
                Ok(result) => result,
                Err(error) => {
                    refusals.push(format!("{profile:?}: {error:#}"));
                    continue;
                }
            };
            let number = |id, kind| {
                result
                    .names
                    .number_of(&Uuid::from_u128(id).to_string(), kind)
            };
            assert_eq!(number(0x820001, "Fld"), None);
            if !matches!(mode, Mode::Unused) {
                let own = number(1001, "Fld").unwrap();
                let shared = number(0x820002, "Fld").unwrap();
                let section = number(10000, "VT").unwrap();
                assert!(own < shared && shared < section);
                if matches!(mode, Mode::Indexed) {
                    let indexed = number(0x820003, "Fld").unwrap();
                    assert!(shared < indexed && indexed < section);
                    assert!(number(0x820003, "ByField").unwrap() > number(20005, "Fld").unwrap());
                }
            }
        }
    }
    assert!(
        refusals.is_empty(),
        "common attribute first-apply refusals: {}",
        refusals.join("; ")
    );
}

#[test]
fn inactive_separation_options_do_not_allocate_a_separator() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let control = common_input(profile, Mode::Automatic, false);
        let reference = plan(&control, &opts).unwrap();
        for property in [
            "UsersSeparation",
            "AuthenticationSeparation",
            "ConfigurationExtensionsSeparation",
        ] {
            let input = common_input(profile, Mode::InactiveSeparation(property), false);
            let id = Uuid::from_u128(0x820002).to_string();
            assert_ne!(input.staged_rows[&id], control.staged_rows[&id]);
            let original = input.staged_rows.clone();
            let actual = plan(&input, &opts)
                .unwrap_or_else(|error| panic!("{profile:?} {property} {error:#}"));
            assert_eq!(input.staged_rows, original);
            assert_eq!(actual.schema.to_text(), reference.schema.to_text());
            assert_eq!(actual.names.to_text(), reference.names.to_text());
            // DBNamesVersion and the generation list get independent UUIDs.
            for (output, expected) in [
                (&actual.files, &reference.files),
                (&actual.params, &reference.params),
            ] {
                assert_eq!(output.len(), expected.len());
                for (row, baseline) in output.iter().zip(expected) {
                    assert_eq!(row.name, baseline.name);
                    if row.name.ends_with(".si") || row.name == "DBNames" {
                        assert!(
                            row.bytes == baseline.bytes,
                            "changed {} with {property}",
                            row.name
                        );
                    }
                }
            }
        }
    }
}
