use super::*;
use common_attribute_source::Mode;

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
