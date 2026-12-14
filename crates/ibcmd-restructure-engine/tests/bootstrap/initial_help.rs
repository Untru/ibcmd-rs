use super::*;

#[test]
fn catalog_help_quick_choice_is_determined_by_mode_and_boolean() {
    use ibcmd_restructure::service_cache::rows::HELP_PROPS;
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (mode, quick, expected) in [
            ("FromForm", false, false),
            ("FromForm", true, false),
            ("QuickChoice", false, true),
            ("QuickChoice", true, true),
            ("BothWays", false, false),
            ("BothWays", true, true),
        ] {
            let input = source_with_additions(
                profile,
                false,
                Some(1),
                false,
                None,
                SourceAdditions {
                    catalog_choice: Some((mode, quick)),
                    ..Default::default()
                },
            )
            .0;
            let owner = descriptor_names(&input, "Catalog").remove(0);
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
                .find(|row| row.name == HELP_PROPS)
                .unwrap();
            let help = HelpProps::parse(&inflate(&row.bytes).unwrap()).unwrap();
            let entry = help
                .entries
                .iter()
                .find(|entry| entry.key == owner)
                .unwrap();
            assert_eq!(
                entry.props.iter().any(|(key, _)| key == "10"),
                expected,
                "{profile:?} mode={mode}, QuickChoice={quick}"
            );
        }
    }
}

#[test]
fn initial_catalog_document_help_bodies_preserve_native_help_reference() {
    use ibcmd_restructure::{brace::Brace, service_cache::rows::HELP_PROPS};
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = object_input(profile, false, Some(1));
        let baseline = plan(&input, &opts).unwrap();
        let page = b"<html><body>Topic</body></html>".to_vec();
        let picture = vec![0, 2, 4, 6];
        let body = format!(
            "\u{feff}{{5,1,\"ru\",\r\n{},1,\"Pic1\",1,\r\n{}\r\n}}",
            ibcmd_1c_text::platform_base64_token(&page),
            ibcmd_1c_text::platform_base64_token(&picture)
        );
        let mut owners = Vec::new();
        for kind in ["Catalog", "Document"] {
            let owner = descriptor_names(&input, kind).remove(0);
            let name = format!("{owner}.1");
            input
                .staged_rows
                .insert(name, deflate(body.as_bytes()).unwrap());
            owners.push(owner);
        }
        regenerate_versions(&mut input);
        let staged = input.staged_rows.clone();
        let result = plan(&input, &opts).unwrap();
        assert!(baseline.warnings.is_empty());
        assert!(
            result
                .warnings
                .iter()
                .any(|warning| warning.contains("linguistic expansion"))
        );
        assert_eq!(input.staged_rows, staged);
        assert_eq!(result.schema, baseline.schema);
        assert_eq!(result.names, baseline.names);
        let help_row = result
            .params
            .iter()
            .find(|row| row.name == HELP_PROPS)
            .unwrap();
        let actual = HelpProps::parse(&inflate(&help_row.bytes).unwrap()).unwrap();
        let mut expected = HelpProps::parse(
            &inflate(
                &baseline
                    .params
                    .iter()
                    .find(|row| row.name == HELP_PROPS)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        for owner in &owners {
            assert!(result.asset_rows.contains(&format!("{owner}.1")));
            let props = &mut expected
                .entries
                .iter_mut()
                .find(|entry| &entry.key == owner)
                .unwrap()
                .props;
            let pos = props
                .iter()
                .position(|(property, _)| property == "3")
                .unwrap();
            props.insert(pos, ("0".into(), Brace::List(vec![
                Brace::str("S"),
                Brace::str(format!("v8config://v8cfgHelp/mdobject/id{owner}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a")),
            ])));
        }
        assert_eq!(actual, expected);
        for row in result
            .params
            .iter()
            .filter(|row| row.name.ends_with(".si") && row.name != HELP_PROPS)
        {
            let old = baseline
                .params
                .iter()
                .find(|old| old.name == row.name)
                .unwrap();
            assert_eq!(
                inflate(&row.bytes).unwrap(),
                inflate(&old.bytes).unwrap(),
                "{}",
                row.name
            );
        }
        let key = format!("{}.1", owners[0]);
        for invalid in [
            format!(
                "\u{feff}{{5,1,\"ru\",\r\n{},0}}",
                ibcmd_1c_text::platform_base64_token(&[0xff])
            ),
            body.replacen("{5,1,", "{5,2,", 1),
            body.replace("\"Pic1\"", "\"ru\""),
            body.replacen("#base64:", "#base64:!", 1),
            format!("{body}{{0}}"),
        ] {
            input
                .staged_rows
                .insert(key.clone(), deflate(invalid.as_bytes()).unwrap());
            regenerate_versions(&mut input);
            assert!(plan(&input, &opts).is_err(), "invalid help body accepted");
        }
        let html = format!("<html><body>{}</body></html>", "test ".repeat(128 * 1024));
        let large = format!(
            "\u{feff}{{5,1,\"ru\",\r\n{},0}}",
            ibcmd_1c_text::platform_base64_token(html.as_bytes())
        );
        let compressed = deflate(large.as_bytes()).unwrap();
        assert!(large.len() > compressed.len() * 200);
        input.staged_rows.insert(key.clone(), compressed);
        regenerate_versions(&mut input);
        let result = plan(&input, &opts).unwrap();
        assert!(result.asset_rows.contains(&key));
    }
}

#[test]
fn initial_populated_help_search_binds_owner_versions_and_literal_positions() {
    use ibcmd_restructure::{
        configuration_service::parse_versions_plain,
        help_search::{self, HelpSearchIndex},
    };
    for (profile, language) in [
        (BootstrapProfile::Platform83, "ru"),
        (BootstrapProfile::Platform85, "en"),
    ] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = object_input(profile, false, Some(1));
        let mut owner_rows = Vec::new();
        for (kind, html) in [
            (
                "Catalog",
                "<html><head><title>Coverage</title></head><body>coverage target</body></html>",
            ),
            ("Document", "<html><head></head><body>help</body></html>"),
        ] {
            let owner = descriptor_names(&input, kind).remove(0);
            let name = format!("{owner}.1");
            let body = format!(
                "\u{feff}{{5,1,\"{language}\",\r\n{},0}}",
                ibcmd_1c_text::platform_base64_token(html.as_bytes())
            );
            input
                .staged_rows
                .insert(name.clone(), deflate(body.as_bytes()).unwrap());
            owner_rows.push((owner, name));
        }
        regenerate_versions(&mut input);
        assert!(
            input.staged_rows.len() <= 20,
            "help body, not long-path count, must trigger rebuild"
        );
        let versions =
            parse_versions_plain(&inflate(&input.staged_rows["versions"]).unwrap()).unwrap();
        let plan = plan(&input, &opts).unwrap();
        let file = |prefix: &str| {
            let name = format!("{prefix}_{language}.bin");
            inflate(
                &plan
                    .files
                    .iter()
                    .find(|row| row.name == name)
                    .expect("native HelpSearch row absent")
                    .bytes,
            )
            .unwrap()
        };
        let index = HelpSearchIndex {
            documents: file("userDocs"),
            vocabulary: file("userVocabulary"),
            postings: file("userPostings"),
        };
        let documents = help_search::decode(&index).unwrap();
        assert_eq!(documents.len(), 2);
        for (at, doc) in documents.iter().enumerate() {
            assert_eq!(doc.id, at as u32 + 1);
            let (owner, name) = &owner_rows[at];
            assert_eq!(
                doc.version_le,
                Uuid::parse_str(&versions.entries[name])
                    .unwrap()
                    .to_bytes_le()
            );
            assert_eq!(
                doc.url,
                format!("v8config://mdobject/id{owner}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a")
            );
        }
        assert_eq!(documents[0].title, "Coverage");
        assert_eq!(
            documents[0].positions,
            BTreeMap::from([("coverage".into(), vec![0, 1]), ("target".into(), vec![2])])
        );
        assert_eq!(documents[1].title, "Документ CovTemplate");
        assert_eq!(
            documents[1].positions,
            BTreeMap::from([("help".into(), vec![0])])
        );
    }
}

#[test]
fn initial_help_search_omits_nil_asset_versions_and_renumbers_survivors() {
    use ibcmd_restructure::{
        configuration_service::parse_versions_plain,
        help_search::{self, HelpSearchIndex},
    };
    for (profile, language) in [
        (BootstrapProfile::Platform83, "ru"),
        (BootstrapProfile::Platform85, "en"),
    ] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut source = object_input(profile, false, Some(1));
        let mut owners = Vec::new();
        for kind in ["Catalog", "Document"] {
            let owner = descriptor_names(&source, kind).remove(0);
            let name = format!("{owner}.1");
            let body = format!(
                "\u{feff}{{5,1,\"{language}\",\r\n{},0}}",
                ibcmd_1c_text::platform_base64_token(b"<html><body>coverage</body></html>")
            );
            source
                .staged_rows
                .insert(name.clone(), deflate(body.as_bytes()).unwrap());
            owners.push((owner, name));
        }
        regenerate_versions(&mut source);
        let plain = inflate(&source.staged_rows["versions"]).unwrap();
        let versions = parse_versions_plain(&plain).unwrap();
        for omitted in [1, 2] {
            let mut input = source.clone();
            let mut text = String::from_utf8(plain.clone()).unwrap();
            for (_, name) in &owners[..omitted] {
                text = text.replace(&versions.entries[name], &Uuid::nil().to_string());
            }
            input
                .staged_rows
                .insert("versions".into(), deflate(text.as_bytes()).unwrap());
            let result = plan(&input, &opts).unwrap();
            let file = |prefix: &str| {
                let name = format!("{prefix}_{language}.bin");
                inflate(
                    &result
                        .files
                        .iter()
                        .find(|row| row.name == name)
                        .unwrap()
                        .bytes,
                )
                .unwrap()
            };
            let docs = help_search::decode(&HelpSearchIndex {
                documents: file("userDocs"),
                postings: file("userPostings"),
                vocabulary: file("userVocabulary"),
            })
            .unwrap();
            assert_eq!(docs.len(), 2 - omitted);
            if let Some(doc) = docs.first() {
                assert_eq!(doc.id, 1);
                assert_eq!(
                    doc.url,
                    format!(
                        "v8config://mdobject/id{}/038b5c85-fb1c-4082-9c4c-e69f8928bf3a",
                        owners[1].0
                    )
                );
            }
            assert!(
                owners
                    .iter()
                    .all(|(_, name)| result.asset_rows.contains(name)),
                "nil versions must not remove stored help bodies"
            );
        }
    }
}

#[test]
fn initial_html_help_index_preserves_visible_text_after_implicit_head_and_raw_script() {
    use ibcmd_restructure::help_search::{self, HelpSearchIndex};
    for (profile, language) in [
        (BootstrapProfile::Platform83, "ru"),
        (BootstrapProfile::Platform85, "en"),
    ] {
        let mut input = object_input(profile, false, Some(1));
        let owner = descriptor_names(&input, "Catalog").remove(0);
        let html = "<html><head><title>A & B</title><style>a:before { content: '<'; }</style><body><script>if(a < b) { x = 2; }</script>visible text</body></html>";
        let body = format!(
            "\u{feff}{{5,1,\"{language}\",\r\n{},0}}",
            ibcmd_1c_text::platform_base64_token(html.as_bytes())
        );
        input
            .staged_rows
            .insert(format!("{owner}.1"), deflate(body.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let plan = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let file = |prefix: &str| {
            let name = format!("{prefix}_{language}.bin");
            inflate(
                &plan
                    .files
                    .iter()
                    .find(|row| row.name == name)
                    .expect("valid HTML HelpSearch row absent")
                    .bytes,
            )
            .unwrap()
        };
        let documents = help_search::decode(&HelpSearchIndex {
            documents: file("userDocs"),
            vocabulary: file("userVocabulary"),
            postings: file("userPostings"),
        })
        .unwrap();
        assert_eq!(documents.len(), 1);
        assert_eq!(documents[0].title, "A & B");
        assert_eq!(
            documents[0].positions,
            BTreeMap::from([
                ("a".into(), vec![0]),
                ("b".into(), vec![1]),
                ("visible".into(), vec![2]),
                ("text".into(), vec![3]),
            ])
        );
    }
}

fn with_indexed_catalog(profile: BootstrapProfile, language: &str) -> BootstrapInput {
    let mut input = object_input(profile, false, Some(1));
    let owner = descriptor_names(&input, "Catalog").remove(0);
    let page = ibcmd_1c_text::platform_base64_token(b"<html><body>Topic</body></html>");
    let body = format!("\u{feff}{{5,1,\"{language}\",\r\n{page},0}}");
    input
        .staged_rows
        .insert(format!("{owner}.1"), deflate(body.as_bytes()).unwrap());
    regenerate_versions(&mut input);
    input
}

#[test]
fn initial_help_replaces_only_empty_or_identical_master_indexes() {
    use ibcmd_restructure::service_cache::help_search_file_names;
    for (profile, language) in [
        (BootstrapProfile::Platform83, "ru"),
        (BootstrapProfile::Platform85, "en"),
    ] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = with_indexed_catalog(profile, language);
        let keys = help_search_file_names(language);
        let planned = plan(&input, &options).unwrap();
        let streams = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            keys.each_ref().map(|name| {
                let row = plan.files.iter().find(|row| row.name == *name).unwrap();
                inflate(&row.bytes).unwrap()
            })
        };
        let expected = streams(&planned);
        assert!(expected.iter().all(|bytes| !bytes.is_empty()));
        let names = keys.each_ref().map(|name| name.to_uppercase());
        input.files.insert(
            format!("userDocs_{language}_0123456789abcdef0123456789abcdef01234567.bin"),
            vec![42],
        );
        input.files.insert("userDocs_de.bin".into(), vec![43]);
        assert_eq!(streams(&plan(&input, &options).unwrap()), expected);
        // Raw DEFLATE 03 00 is a complete zero-byte stream. A single
        // stream does not establish ownership of the other two names.
        let empty = vec![3, 0];
        input.files.insert(names[0].clone(), empty.clone());
        assert!(plan(&input, &options).is_err());
        for key in &names {
            input.files.insert(key.clone(), empty.clone());
        }
        assert_eq!(streams(&plan(&input, &options).unwrap()), expected);
        for (name, body) in names.iter().zip(&expected) {
            input.files.insert(name.clone(), deflate(body).unwrap());
        }
        let unchanged = plan(&input, &options).unwrap();
        assert!(unchanged.files.iter().all(|row| !keys.contains(&row.name)));
        let mut stale = input.clone();
        regenerate_versions(&mut stale);
        assert!(
            plan(&stale, &options).is_err(),
            "replaced an index from another generation"
        );
        for name in &names {
            let original = input.files.remove(name).unwrap();
            for replacement in [
                None,
                Some(vec![]),
                Some([empty.as_slice(), &[0]].concat()),
                Some(deflate(b"unrecognized").unwrap()),
                Some(empty.clone()),
            ] {
                if let Some(row) = replacement {
                    input.files.insert(name.clone(), row);
                }
                let Err(error) = plan(&input, &options) else {
                    panic!("overwrote incomplete or unverified index {name}")
                };
                assert!(format!("{error:#}").contains("HelpSearch"), "{error:#}");
            }
            input.files.insert(name.clone(), original);
        }
    }
}

#[test]
fn help_language_cannot_address_a_search_shard_or_a_path() {
    for (profile, code) in [
        (BootstrapProfile::Platform83, "ru"),
        (BootstrapProfile::Platform85, "en"),
    ] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = with_indexed_catalog(profile, code);
        let language = descriptor_names(&input, "Language").remove(0);
        let original = String::from_utf8(inflate(&input.staged_rows[&language]).unwrap()).unwrap();
        let (before, after) = original.rsplit_once(&format!("\"{code}\"")).unwrap();
        for invalid in [
            "en_0123456789abcdef0123456789abcdef01234567",
            "../en",
            "ru\\en",
            "en.bin",
            "en ",
            "en__us",
        ] {
            let modified = format!("{before}\"{invalid}\"{after}");
            input
                .staged_rows
                .insert(language.clone(), deflate(modified.as_bytes()).unwrap());
            regenerate_versions(&mut input);
            let Err(error) = plan(&input, &options) else {
                panic!("invalid HelpSearch language accepted {invalid}")
            };
            assert!(format!("{error:#}").contains("HelpSearch"), "{error:#}");
        }
    }
}
