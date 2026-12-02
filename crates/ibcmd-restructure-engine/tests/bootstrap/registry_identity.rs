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
fn invalid_metadata_identifiers_never_produce_an_initial_registry() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = common_resources::populated_input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for (kind, key) in targets(&original) {
            for name in ["Bad\"Name", "Bad.Name", "Bad Name", "1Bad", "Bad/Name"] {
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
        "invalid metadata identifiers were admitted: {}",
        accepted.join("; ")
    );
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
                "{},{},{},\"{}\",\r\n{{1,3,\r\n{{\"{}\",\"Текст \"\"с кавычками\"\" & 资源\"}},\r\n{{\"en-US\",\"Текст \"\"с кавычками\"\" & 资源\"}},\r\n{{\"x-private\",\"Текст \"\"с кавычками\"\" & 资源\"}}\r\n}},0,0",
                before.uuid, before.parent, before.kind, name, long_tag,
            );
            let mut expected = plain.clone();
            expected.splice(before.start..before.end, expected_record.into_bytes());
            assert_eq!(actual, expected, "{profile:?}/{key}");
        }
    }
}
