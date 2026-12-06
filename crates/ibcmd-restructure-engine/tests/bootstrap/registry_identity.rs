use super::*;
use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row_strict, serialize_row};

fn targets(input: &BootstrapInput) -> Vec<(&'static str, String)> {
    vec![
        ("CommonPicture", Uuid::from_u128(0x100).to_string()),
        ("TextDocument", Uuid::from_u128(0x1000).to_string()),
        ("BinaryData", Uuid::from_u128(0x10).to_string()),
        (
            "CommonModule",
            descriptor_names(input, "CommonModule").remove(0),
        ),
    ]
}

#[test]
fn native_registry_storage_names_are_preserved_without_identifier_rewriting() {
    use ibcmd_restructure::service_cache::rows;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let baseline = common_resources::populated_input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = plan(&baseline, &opts).unwrap();
        let registry =
            |result: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
                inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == rows::REGISTRY)
                        .unwrap()
                        .bytes,
                )
                .unwrap()
            };
        let old_registry = registry(&original);
        let parsed = ibcmd_restructure_engine::si::parse(&old_registry).unwrap();
        let mut keys = targets(&baseline);
        keys.push((
            "CommonForm",
            descriptor_names(&baseline, "CommonForm").remove(0),
        ));
        // Each record is replaced within its original span; all other
        // registry bytes, schema and service rows must remain identical.
        let mut entries = keys
            .iter()
            .map(|(_, key)| {
                parsed
                    .records
                    .iter()
                    .find(|record| record.uuid == *key)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.start));
        for (prefix, suffix) in [
            ("", "#Probe"),
            ("#", ""),
            ("1", ""),
            ("", " WithSpace"),
            ("", ".Dot"),
            ("", "-Dash"),
        ] {
            let mut changed = baseline.clone();
            let mut expected = old_registry.clone();
            for entry in &entries {
                let name = format!("{prefix}{}{suffix}", entry.name);
                let source =
                    String::from_utf8(inflate(&changed.staged_rows[&entry.uuid]).unwrap()).unwrap();
                let marker = format!("\"{}\"", entry.name);
                assert_eq!(source.matches(&marker).count(), 1);
                let replacement = format!("\"{name}\"");
                changed.staged_rows.insert(
                    entry.uuid.clone(),
                    deflate(source.replace(&marker, &replacement).as_bytes()).unwrap(),
                );
                let record =
                    String::from_utf8(old_registry[entry.start..entry.end].to_vec()).unwrap();
                expected.splice(
                    entry.start..entry.end,
                    record.replacen(&marker, &replacement, 1).into_bytes(),
                );
            }
            let result =
                plan(&changed, &opts).expect("native stored names need not be BSL identifiers");
            assert_eq!(registry(&result), expected);
            assert_eq!(result.schema.to_text(), original.schema.to_text());
            assert_eq!(result.names, original.names);
            for row in result
                .params
                .iter()
                .filter(|r| r.name.ends_with(".si") && r.name != rows::REGISTRY)
            {
                let old = original
                    .params
                    .iter()
                    .find(|other| other.name == row.name)
                    .unwrap();
                assert_eq!(inflate(&row.bytes).unwrap(), inflate(&old.bytes).unwrap());
            }
        }
    }
}

fn mutate_header(input: &mut BootstrapInput, key: &str, edit: impl FnOnce(&mut Vec<Brace>)) {
    let mut tree = parse_row_strict(&inflate(&input.staged_rows[key]).unwrap()).unwrap();
    let Brace::List(root) = &mut tree else {
        unreachable!()
    };
    let Brace::List(record) = &mut root[1] else {
        unreachable!()
    };
    let Brace::List(header) = &mut record[1] else {
        unreachable!()
    };
    edit(header);
    // These probes are syntactically valid stored descriptors, not bad escaping.
    let bytes = serialize_row(&tree);
    assert_eq!(parse_row_strict(&bytes).unwrap(), tree);
    input
        .staged_rows
        .insert(key.to_owned(), deflate(&bytes).unwrap());
}

#[test]
fn nested_subsystem_name_is_one_verbatim_segment_not_a_split_logical_path() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                subsystems: true,
                ..Default::default()
            },
        );
        for (id, old, new) in [
            (
                "d585149c-6ae8-5b2f-97fa-260af15677f3",
                "CovRightsTree",
                "Root.Dot",
            ),
            (
                "5d06fab7-e0b8-5156-8044-a1c0c31c74a3",
                "CovChildA",
                "Child.Subsystem.Dot",
            ),
        ] {
            let text = String::from_utf8(inflate(&input.staged_rows[id]).unwrap()).unwrap();
            let marker = format!("\"{old}\"");
            assert_eq!(text.matches(&marker).count(), 1);
            input.staged_rows.insert(
                id.into(),
                deflate(text.replace(&marker, &format!("\"{new}\"")).as_bytes()).unwrap(),
            );
        }
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let registry = inflate(
            &result
                .params
                .iter()
                .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let records = ibcmd_restructure_engine::si::parse(&registry).unwrap();
        let parent = records
            .records
            .iter()
            .find(|row| row.uuid == "d585149c-6ae8-5b2f-97fa-260af15677f3")
            .unwrap();
        let child = records
            .records
            .iter()
            .find(|row| row.uuid == "5d06fab7-e0b8-5156-8044-a1c0c31c74a3")
            .unwrap();
        assert_eq!(parent.name, "Root.Dot");
        assert_eq!(child.name, "Child.Subsystem.Dot");
        assert_eq!(child.parent, parent.uuid);
    }
}

#[test]
fn invalid_metadata_source_segments_never_produce_an_initial_registry() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = common_resources::populated_input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for (kind, key) in targets(&original) {
            for name in [
                "Bad\"Name",
                "Bad/Name",
                "Bad\\Name",
                "Bad:Name",
                "Bad\nName",
                "",
                ".",
                "..",
                " trailing",
                "trailing ",
                "terminal.",
                "NUL",
                "aux.xml",
                "COM¹",
                "LPT9",
            ] {
                let mut input = original.clone();
                mutate_header(&mut input, &key, |header| header[2] = Brace::str(name));
                if plan(&input, &opts).is_ok() {
                    accepted.push(format!("{profile:?}/{kind}/{name:?}"));
                }
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "invalid metadata source segments were admitted: {}",
        accepted.join("; ")
    );
}

#[test]
fn distinct_root_and_inline_owners_cannot_publish_one_logical_name() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(2),
            false,
            MemberSource {
                own_attributes: true,
                ..Default::default()
            },
        );
        let catalog = descriptor_names(&input, "Catalog");
        let other = catalog
            .iter()
            .find(|id| {
                String::from_utf8(inflate(&input.staged_rows[*id]).unwrap())
                    .unwrap()
                    .contains("\"CovUseStandardCommands_false\"")
            })
            .unwrap()
            .clone();
        for name in [
            "CovTemplate.Attribute.OwnText",
            "covtemplate.attribute.owntext",
        ] {
            let mut candidate = input.clone();
            let plain =
                String::from_utf8(inflate(&candidate.staged_rows[&other]).unwrap()).unwrap();
            candidate.staged_rows.insert(
                other.clone(),
                deflate(
                    plain
                        .replace("\"CovUseStandardCommands_false\"", &format!("\"{name}\""))
                        .as_bytes(),
                )
                .unwrap(),
            );
            let error = format!(
                "{:#}",
                plan(
                    &candidate,
                    &BootstrapOptions {
                        profile,
                        ..options()
                    }
                )
                .unwrap_err()
            );
            assert!(error.contains("ambiguous logical metadata name"), "{error}");
        }
    }
}

#[test]
fn malformed_synonym_language_codes_never_produce_an_initial_registry() {
    let mut accepted = Vec::new();
    let cases = [
        vec![("e\"n", "Text")],
        vec![("", "Text")],
        vec![("en", "First"), ("en", "Second")],
        vec![("en US", "Text")],
        vec![("en\nUS", "Text")],
        vec![("en--US", "Text")],
        vec![("-en", "Text")],
        vec![("en_", "Text")],
    ];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = common_resources::populated_input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for (kind, key) in targets(&original) {
            for pairs in &cases {
                let mut input = original.clone();
                let mut localized = vec![Brace::num(pairs.len() as i64)];
                for (language, text) in pairs {
                    localized.extend([Brace::str(*language), Brace::str(*text)]);
                }
                mutate_header(&mut input, &key, |header| {
                    header[3] = Brace::List(localized)
                });
                if plan(&input, &opts).is_ok() {
                    accepted.push(format!("{profile:?}/{kind}/{pairs:?}"));
                }
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "invalid synonym language codes were admitted: {}",
        accepted.join("; ")
    );
}

#[test]
fn unicode_identifiers_and_quoted_display_text_keep_the_complete_registry() {
    let name = "Имя_资源É1";
    let long_tag = "arbitraryprimary_Latn_REGION123_private";
    let display = "Текст \"с кавычками\" & 资源";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = common_resources::populated_input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let baseline = plan(&original, &opts).unwrap();
        let plain = inflate(
            &baseline
                .params
                .iter()
                .find(|r| r.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let registry = ibcmd_restructure_engine::si::parse(&plain).unwrap();
        for (_, key) in targets(&original) {
            let mut input = original.clone();
            mutate_header(&mut input, &key, |header| {
                header[2] = Brace::str(name);
                header[3] = Brace::List(vec![
                    Brace::num(3),
                    Brace::str("x-private"),
                    Brace::str(display),
                    Brace::str(long_tag),
                    Brace::str(display),
                    Brace::str("en-US"),
                    Brace::str(display),
                ]);
            });
            let result = plan(&input, &opts).unwrap();
            let actual = inflate(
                &result
                    .params
                    .iter()
                    .find(|r| r.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                    .unwrap()
                    .bytes,
            )
            .unwrap();
            parse_row_strict(&actual).unwrap();
            ibcmd_restructure_engine::si::parse(&actual).unwrap();
            let before = registry.records.iter().find(|r| r.uuid == key).unwrap();
            let expected_record = format!(
                "{},{},{},\"{}\",\r\n{{1,3,\r\n{{\"x-private\",\"Текст \"\"с кавычками\"\" & 资源\"}},\r\n{{\"{}\",\"Текст \"\"с кавычками\"\" & 资源\"}},\r\n{{\"en-US\",\"Текст \"\"с кавычками\"\" & 资源\"}}\r\n}},0,0",
                before.uuid, before.parent, before.kind, name, long_tag,
            );
            let mut expected = plain.clone();
            expected.splice(before.start..before.end, expected_record.into_bytes());
            assert_eq!(actual, expected, "{profile:?}/{key}");
        }
    }
}
