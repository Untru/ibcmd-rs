use super::*;

#[derive(Clone, Copy)]
pub(super) enum Case {
    Picture,
    Text,
    Binary,
    Mixed,
    Spreadsheet,
    Schema,
    AddIn,
    Graphical,
}

impl Case {
    fn objects(self) -> Vec<(&'static str, &'static str, &'static str, u128)> {
        let mut result = Vec::new();
        if matches!(self, Self::Picture | Self::Mixed) {
            result.push(("CommonPictures", "CovTemplate", "ResourcePicture", 0x100));
        }
        if matches!(self, Self::Text | Self::Mixed) {
            result.push((
                "CommonTemplates",
                "CovTemplateType_TextDocument",
                "ResourceText",
                0x1000,
            ));
        }
        if matches!(self, Self::Binary | Self::Mixed) {
            result.push((
                "CommonTemplates",
                "CovTemplateType_BinaryData",
                "ResourceBinary",
                0x10,
            ));
        }
        if matches!(self, Self::Spreadsheet) {
            result.push((
                "CommonTemplates",
                "CovTemplate",
                "ResourceSpreadsheet",
                0x10000a,
            ));
        }
        if matches!(self, Self::Schema) {
            result.push((
                "CommonTemplates",
                "CovTemplateType_DataCompositionSchema",
                "ResourceSchema",
                0x10000b,
            ));
        }
        if matches!(self, Self::AddIn) {
            result.push((
                "CommonTemplates",
                "CovTemplateType_AddIn",
                "ResourceAddIn",
                0x10000c,
            ));
        }
        if matches!(self, Self::Graphical) {
            result.extend([
                (
                    "CommonTemplates",
                    "CovGraphicalSchemaBody",
                    "ResourceGraphicalBody",
                    0x10000d,
                ),
                (
                    "CommonTemplates",
                    "CovGraphicalSchemaGif",
                    "ResourceGraphicalGif",
                    0x10000e,
                ),
                (
                    "CommonTemplates",
                    "CovGraphicalSchemaImage",
                    "ResourceGraphicalImage",
                    0x10000f,
                ),
                (
                    "CommonTemplates",
                    "CovGraphicalSchemaPng",
                    "ResourceGraphicalPng",
                    0x100010,
                ),
                (
                    "CommonTemplates",
                    "CovVerticalBrackets",
                    "ResourceGraphicalBrackets",
                    0x100011,
                ),
            ]);
        }
        result
    }

    pub(super) fn extend_source(
        self,
        profile: BootstrapProfile,
        source: &std::path::Path,
        configuration: &mut Vec<u8>,
        files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    ) {
        let version = match profile {
            BootstrapProfile::Platform83 => "8.3.27.2342",
            BootstrapProfile::Platform85 => "8.5.1.1150",
        };
        let coverage = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(version);
        let mut children = String::new();
        for (collection, template, name, identity) in self.objects() {
            let set = collection.to_ascii_lowercase();
            let path = if matches!(self, Self::Graphical) {
                graphical_fixture_root(profile).join(format!("{collection}/{template}.xml"))
            } else {
                coverage.join(format!("{set}/native/{collection}/{template}.xml"))
            };
            let bytes = std::fs::read(path).unwrap();
            let document =
                ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&bytes).unwrap();
            let object = document.object().unwrap();
            let old_uuid = object.attr("uuid").unwrap();
            let uuid = Uuid::from_u128(identity).to_string();
            let xml = String::from_utf8(bytes.clone())
                .unwrap()
                .replace(old_uuid, &uuid)
                .replace(
                    &format!("<Name>{template}</Name>"),
                    &format!("<Name>{name}</Name>"),
                );
            files.push((
                source.join(format!("{collection}/{name}.xml")),
                Arc::new(xml.into_bytes()),
            ));
            let kind = collection.strip_suffix('s').unwrap();
            children.push_str(&format!("<{kind}>{name}</{kind}>"));
        }
        let xml = String::from_utf8(configuration.clone()).unwrap();
        assert_eq!(xml.matches("</ChildObjects>").count(), 1);
        *configuration = xml
            .replace("</ChildObjects>", &(children + "</ChildObjects>"))
            .into_bytes();
    }
}

fn graphical_fixture_root(profile: BootstrapProfile) -> PathBuf {
    let version = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{version}/combined/native"
    ))
}

#[test]
fn initial_graphical_template_native_body_is_preserved_without_service_changes() {
    use ibcmd_metadata_model::metadata_model::{
        bodies_rows::compile_body_rows,
        brace::{Brace, parse_row_strict, serialize_row},
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = mixed_input(profile, Some(Case::Graphical));
        let baseline = plan(&input, &opts).unwrap();
        let root = graphical_fixture_root(profile);
        let version = match profile {
            BootstrapProfile::Platform83 => "2.20",
            BootstrapProfile::Platform85 => "2.21",
        };
        let context = DescriptorContext::with_files(&root, version, &[]).unwrap();
        let mut body_names = Vec::new();
        for (collection, template, _, identity) in Case::Graphical.objects() {
            let descriptor = root.join(format!("{collection}/{template}.xml"));
            let xml = std::fs::read(&descriptor).unwrap();
            let bodies = compile_body_rows("CommonTemplate", &descriptor, &xml, &context).unwrap();
            assert_eq!(bodies.len(), 1);
            let name = format!("{}.0", Uuid::from_u128(identity));
            input
                .staged_rows
                .insert(name.clone(), deflate(&bodies[0].text).unwrap());
            body_names.push(name);
        }
        regenerate_versions(&mut input);
        let staged = input.staged_rows.clone();
        let result = plan(&input, &opts).unwrap();
        assert_eq!(input.staged_rows, staged);
        for name in &body_names {
            assert!(result.asset_rows.contains(name));
        }
        assert_eq!(result.schema, baseline.schema);
        assert_eq!(result.names, baseline.names);
        for row in result.params.iter().filter(|r| r.name.ends_with(".si")) {
            let old = baseline
                .params
                .iter()
                .find(|old| old.name == row.name)
                .unwrap();
            assert_eq!(inflate(&row.bytes).unwrap(), inflate(&old.bytes).unwrap());
        }
        let name = &body_names[0];
        let mut corrupt = parse_row_strict(&inflate(&input.staged_rows[name]).unwrap()).unwrap();
        *corrupt.as_list_mut().unwrap().last_mut().unwrap() = Brace::num(0);
        input
            .staged_rows
            .insert(name.clone(), deflate(&serialize_row(&corrupt)).unwrap());
        regenerate_versions(&mut input);
        assert!(
            plan(&input, &opts).is_err(),
            "malformed graphical body accepted"
        );
        input.staged_rows = staged;
        fn corrupt_png(node: &mut Brace) -> bool {
            match node {
                Brace::Atom(value) if value.starts_with("#base64:") => {
                    let mut bytes = ibcmd_1c_text::decode_base64_mime_lenient(
                        value.strip_prefix("#base64:").unwrap(),
                    )
                    .unwrap();
                    bytes[0] ^= 1;
                    *value = format!("#base64:{}", ibcmd_1c_text::encode_base64(&bytes));
                    true
                }
                Brace::List(items) => items.iter_mut().any(corrupt_png),
                _ => false,
            }
        }
        let png = &body_names[3];
        let mut corrupt = parse_row_strict(&inflate(&input.staged_rows[png]).unwrap()).unwrap();
        assert!(corrupt_png(&mut corrupt));
        input
            .staged_rows
            .insert(png.clone(), deflate(&serialize_row(&corrupt)).unwrap());
        regenerate_versions(&mut input);
        assert!(
            plan(&input, &opts).is_err(),
            "malformed inline image accepted"
        );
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
        let root = graphical_fixture_root(profile).join("Catalogs/CovErpParityHelpNoExt/Ext/Help");
        let page = std::fs::read(root.join("ru.html")).unwrap();
        let picture = std::fs::read(root.join("_files/Pic1")).unwrap();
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
fn initial_help_attachment_is_not_limited_by_canonical_asset_quota() {
    let profile = BootstrapProfile::Platform85;
    let opts = BootstrapOptions {
        profile,
        ..options()
    };
    let mut input = object_input(profile, false, Some(1));
    let owner = descriptor_names(&input, "Catalog").remove(0);
    let key = format!("{owner}.1");
    // Only a few dozen KiB on disk: the decoded attachment exceeds the
    // neutral canonical Asset model's historical 32 MiB boundary.
    let attachment = ibcmd_1c_text::platform_base64_token(&vec![0x41; 33 * 1024 * 1024]);
    let page = ibcmd_1c_text::platform_base64_token(b"<html><body>help</body></html>");
    let body =
        format!("\u{feff}{{5,1,\"ru\",\r\n{page},1,\"document.bin\",1,\r\n{attachment}\r\n}}");
    let blob = deflate(body.as_bytes()).unwrap();
    assert!(blob.len() < 1024 * 1024);
    input.staged_rows.insert(key.clone(), blob);
    regenerate_versions(&mut input);
    let result = plan(&input, &opts).unwrap();
    assert!(result.asset_rows.contains(&key));
}

#[test]
fn empty_help_search_files_follow_native_initial_rebuild_threshold_and_language() {
    for (profile, language) in [
        (BootstrapProfile::Platform83, "ru"),
        (BootstrapProfile::Platform85, "en"),
    ] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let baseline = member_source_input(profile, false, None, false, MemberSource::default());
        let count = baseline.staged_rows.len();
        assert!(count < 19);
        // A CommonModule contributes a descriptor and its module asset.
        // Probe the nearest counts on either side of the measured trigger.
        let short = 20 - (20 - count) % 2;
        for rows in [short, short + 2] {
            let input = member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    extra_modules: (rows - count) / 2,
                    ..Default::default()
                },
            );
            assert_eq!(input.staged_rows.len(), rows);
            let plan = plan(&input, &opts).unwrap();
            let mut help = plan
                .files
                .iter()
                .filter(|row| row.name.starts_with("user"))
                .map(|row| (&row.name, &row.bytes))
                .collect::<Vec<_>>();
            help.sort();
            if rows <= 20 {
                assert!(
                    help.is_empty(),
                    "short initial publication generated a HelpSearch index"
                );
            } else {
                let expected = [
                    format!("userDocs_{language}.bin"),
                    format!("userPostings_{language}.bin"),
                    format!("userVocabulary_{language}.bin"),
                ];
                assert_eq!(help.len(), 3);
                for ((actual, payload), name) in help.iter().zip(&expected) {
                    assert_eq!(*actual, name);
                    assert_eq!(payload.as_slice(), [0x03, 0x00]);
                }
            }
        }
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
        service_cache::help_search_document_url,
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
                assert_eq!(doc.url, help_search_document_url(&owners[1].0));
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

#[test]
fn initial_catalog_additional_index_preserves_new_generation_schema() {
    use ibcmd_restructure::{brace::Brace, schema::TableView};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = object_input(profile, false, Some(1));
        let baseline = plan(&input, &opts).unwrap();
        let owner = descriptor_names(&input, "Catalog").remove(0);
        let asset = format!("{owner}.1d");
        let identity = Uuid::from_u128(0x1add).to_string();
        let body = format!(
            concat!(
                "\u{feff}{{1,{{1,{{\"#\",4b3b32e1-14f6-4ce8-b4c4-1bc85a74237e,",
                "{{1,{identity},{{2,{{\"#\",07c5e7a4-56de-47f1-9895-724a499e8a8c,{{1,{{-2}}}}}},",
                "{{\"#\",07c5e7a4-56de-47f1-9895-724a499e8a8c,{{1,{{-3}}}}}}}},",
                "{{0}},\"GeneratedIndex\",{{0,{owner}}},1,00000000-0000-0000-0000-000000000000}}}}}}}}"
            ),
            identity = identity,
            owner = owner
        );
        input
            .staged_rows
            .insert(asset.clone(), deflate(body.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let staged = input.staged_rows.clone();
        let result = plan(&input, &opts).unwrap();
        assert_eq!(input.staged_rows, staged);
        assert!(result.asset_rows.contains(&asset));
        assert_eq!(result.names, baseline.names);
        let number = result.names.number_of(&owner, "Reference").unwrap();
        let table = format!("Reference{number}");
        let position = baseline.schema.position(&table).unwrap();
        let mut expected = baseline.schema.tables().to_vec();
        let old = expected[position].as_list_mut().unwrap();
        let indexes = old[6].as_list_mut().unwrap();
        indexes.push(Brace::List(vec![
            Brace::str("Additional1"),
            Brace::num(0),
            Brace::List(vec![
                Brace::num(2),
                Brace::str("Code"),
                Brace::str("Description"),
            ]),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0),
            Brace::List(vec![Brace::num(0)]),
            Brace::num(1),
            Brace::num(1),
        ]));
        indexes[0] = Brace::num((indexes.len() - 1) as i64);
        old[13] = Brace::num(1);
        old.extend([
            Brace::str("NewGen.AdditionalIndexes"),
            Brace::str("Additional1"),
        ]);
        assert_eq!(result.schema.tables(), expected);
        let view = TableView::new(&expected[position]).unwrap();
        assert_eq!(view.indexes().unwrap().last().unwrap().name, "Additional1");
        // Native File keeps this declaration in DBSchema but does not create a
        // corresponding physical index. The portable initial table plan must
        // not add a regular immediate index for this new-generation entry.
        assert_eq!(result.created_tables, baseline.created_tables);
        for row in result.params.iter().filter(|row| row.name.ends_with(".si")) {
            let prior = baseline
                .params
                .iter()
                .find(|prior| prior.name == row.name)
                .unwrap();
            assert_eq!(
                inflate(&row.bytes).unwrap(),
                inflate(&prior.bytes).unwrap(),
                "{}",
                row.name
            );
        }
        for wrong in [
            body.replace(&owner, &Uuid::from_u128(0x1337).to_string()),
            body.replace("{-2}", "{-999}"),
            body.replacen("{2,", "{3,", 1),
        ] {
            input
                .staged_rows
                .insert(asset.clone(), deflate(wrong.as_bytes()).unwrap());
            regenerate_versions(&mut input);
            assert!(plan(&input, &opts).is_err());
        }
    }
}

#[test]
fn initial_multi_additional_indexes_bind_includes_and_refuse_incoherent_schema() {
    use ibcmd_restructure::{
        brace::{Brace, serialize_row},
        schema::{TableView, declared_indexes_lossless},
    };
    let list = |items| Brace::List(items);
    let atom = |value: &str| Brace::atom(value);
    let standard = |code| {
        list(vec![
            Brace::str("#"),
            atom("07c5e7a4-56de-47f1-9895-724a499e8a8c"),
            list(vec![Brace::num(1), list(vec![Brace::num(code)])]),
        ])
    };
    let owned = |id: &str| {
        list(vec![
            Brace::str("#"),
            atom("07c5e7a4-56de-47f1-9895-724a499e8a8c"),
            list(vec![Brace::num(1), list(vec![Brace::num(0), atom(id)])]),
        ])
    };
    let counted = |mut values: Vec<Brace>| {
        values.insert(0, Brace::num(values.len() as i64));
        list(values)
    };
    let record = |owner: &str, id: &str, name: &str, keys: Vec<Brace>, includes: Vec<Brace>| {
        list(vec![
            Brace::str("#"),
            atom("4b3b32e1-14f6-4ce8-b4c4-1bc85a74237e"),
            list(vec![
                Brace::num(1),
                atom(id),
                counted(keys),
                counted(includes),
                Brace::str(name),
                list(vec![Brace::num(0), atom(owner)]),
                Brace::num(1),
                atom("00000000-0000-0000-0000-000000000000"),
            ]),
        ])
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                ..Default::default()
            },
        );
        let baseline = plan(&input, &opts).unwrap();
        let owner = descriptor_names(&input, "Catalog").remove(0);
        let member = Uuid::from_u128(1001).to_string();
        let key = format!("{owner}.1d");
        let first = record(
            &owner,
            "ea2433a9-b6ff-5c7f-b904-4d487f959e14",
            "IndexA",
            vec![standard(-2), standard(-3)],
            vec![],
        );
        let second = record(
            &owner,
            "11111111-1111-4111-8111-111111111111",
            "IndexB",
            vec![owned(&member)],
            vec![standard(-7)],
        );
        let body = list(vec![
            Brace::num(1),
            counted(vec![first.clone(), second.clone()]),
        ]);
        input
            .staged_rows
            .insert(key.clone(), deflate(&serialize_row(&body)).unwrap());
        regenerate_versions(&mut input);
        let result = plan(&input, &opts).unwrap();
        let number = result.names.number_of(&owner, "Reference").unwrap();
        let field = format!("Fld{}", result.names.number_of(&member, "Fld").unwrap());
        let position = result
            .schema
            .position(&format!("Reference{number}"))
            .unwrap();
        let schema = &result.schema.tables()[position];
        let table = TableView::new(schema).unwrap();
        assert_eq!(
            table.additional_index_names().unwrap(),
            ["Additional1", "Additional2"]
        );
        assert_eq!(
            table.indexes().unwrap().last().unwrap().fields,
            [field.as_str()]
        );
        let items = schema.as_list().unwrap();
        assert_eq!(
            &items[13..],
            [
                Brace::num(1),
                Brace::str("NewGen.AdditionalIndexes"),
                Brace::str("Additional1,Additional2")
            ]
        );
        let added = items[6]
            .as_list()
            .unwrap()
            .last()
            .unwrap()
            .as_list()
            .unwrap();
        assert_eq!(added[6], list(vec![Brace::num(1), Brace::str("Marked")]));
        assert_eq!(result.created_tables, baseline.created_tables);
        assert_eq!(
            declared_indexes_lossless(&table, None).unwrap(),
            declared_indexes_lossless(&baseline.schema.view(position).unwrap(), None).unwrap()
        );

        // A stored logical schema must not be able to suppress an ordinary
        // physical index or silently publish dangling deferred references.
        let mut bad = schema.clone();
        let table_items = bad.as_list_mut().unwrap();
        let deferred = table_items[6]
            .as_list_mut()
            .unwrap()
            .last_mut()
            .unwrap()
            .as_list_mut()
            .unwrap();
        deferred[2] = list(vec![Brace::num(1), Brace::str("DoesNotExist")]);
        assert!(TableView::new(&bad).is_err());
        let mut bad = schema.clone();
        bad.as_list_mut().unwrap().truncate(14);
        bad.as_list_mut().unwrap()[13] = Brace::num(0);
        assert!(TableView::new(&bad).is_err());
        let mut bad = schema.clone();
        let table_items = bad.as_list_mut().unwrap();
        table_items[15] = Brace::str("ByPredefinedIDNotUniq,Additional2");
        let indexes = table_items[6].as_list_mut().unwrap();
        let regular = indexes[1].as_list_mut().unwrap();
        regular[7] = Brace::num(1);
        regular[8] = Brace::num(1);
        assert!(TableView::new(&bad).is_err());
        let mut bad = schema.clone();
        let deferred = bad.as_list_mut().unwrap()[6]
            .as_list_mut()
            .unwrap()
            .last_mut()
            .unwrap()
            .as_list_mut()
            .unwrap();
        deferred[6] = list(vec![Brace::num(1), Brace::str(&field)]);
        assert!(TableView::new(&bad).is_err());
        let duplicate = record(
            &owner,
            "EA2433A9-B6FF-5C7F-B904-4D487F959E14",
            "IndexB",
            vec![owned(&member)],
            vec![],
        );
        let body = list(vec![Brace::num(1), counted(vec![first, duplicate])]);
        input
            .staged_rows
            .insert(key, deflate(&serialize_row(&body)).unwrap());
        regenerate_versions(&mut input);
        assert!(plan(&input, &opts).is_err());
    }
}

fn mixed_input(profile: BootstrapProfile, resources: Option<Case>) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            own_attributes: true,
            line_length: Some(5),
            common_form: true,
            owned_forms: true,
            common_resources: resources,
            ..Default::default()
        },
    )
}

fn require_resources(case: Case) {
    let mut refusals = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut opts = options();
        opts.profile = profile;
        plan(&mixed_input(profile, None), &opts)
            .expect("the existing mixed baseline must be valid");
        let input = mixed_input(profile, Some(case));
        let before = input.staged_rows.clone();
        let result = match plan(&input, &opts) {
            Ok(result) => result,
            Err(error) => {
                refusals.push(format!("{profile:?}: {error:#}"));
                continue;
            }
        };
        assert_eq!(input.staged_rows, before);
        let row = result
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
            .unwrap();
        let registry = ibcmd_restructure_engine::si::parse(&inflate(&row.bytes).unwrap()).unwrap();
        for (_, _, name, id) in case.objects() {
            let uuid = Uuid::from_u128(id).to_string();
            assert!(
                registry
                    .records
                    .iter()
                    .any(|record| record.uuid == uuid && record.name == name)
            );
        }
    }
    assert!(
        refusals.is_empty(),
        "native common resource families need a complete initial plan: {}",
        refusals.join("; ")
    );
}

#[test]
fn initial_empty_common_picture_keeps_the_existing_mixed_configuration() {
    require_resources(Case::Picture);
}

#[test]
fn initial_empty_text_template_keeps_the_existing_mixed_configuration() {
    require_resources(Case::Text);
}

#[test]
fn initial_empty_binary_template_keeps_the_existing_mixed_configuration() {
    require_resources(Case::Binary);
}

#[test]
fn initial_empty_spreadsheet_template_keeps_the_existing_mixed_configuration() {
    require_resources(Case::Spreadsheet);
}

#[test]
fn initial_empty_schema_template_keeps_the_existing_mixed_configuration() {
    require_resources(Case::Schema);
}

#[test]
fn initial_addin_uses_the_exact_binary_template_envelope() {
    use ibcmd_compiler_families::compiler::families::template_payload;

    require_resources(Case::AddIn);
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = mixed_input(profile, Some(Case::AddIn));
        let baseline = plan(&input, &opts).unwrap();
        let name = format!("{}.0", Uuid::from_u128(0x10000c));
        let body = template_payload::encode_binary(b"\0\x80\xffaddin").unwrap();
        input.staged_rows.insert(name.clone(), body);
        regenerate_versions(&mut input);
        let result = plan(&input, &opts).unwrap();
        assert!(result.asset_rows.contains(&name));
        for row in result.params.iter().filter(|row| row.name.ends_with(".si")) {
            let expected = baseline
                .params
                .iter()
                .find(|expected| expected.name == row.name)
                .unwrap();
            assert_eq!(
                inflate(&row.bytes).unwrap(),
                inflate(&expected.bytes).unwrap()
            );
        }
        input
            .staged_rows
            .insert(name, deflate(b"not a binary template envelope").unwrap());
        regenerate_versions(&mut input);
        assert!(plan(&input, &opts).is_err());
    }
}

pub(super) fn coverage_body(profile: BootstrapProfile, set: &str, name: &str) -> Vec<u8> {
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};

    let version = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1150",
    };
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/1c-fixtures/coverage")
        .join(version)
        .join(set);
    let source = std::fs::read(
        path.join("native/CommonTemplates")
            .join(format!("{name}.xml")),
    )
    .unwrap();
    let document = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&source).unwrap();
    let body_name = format!("{}.0", document.object().unwrap().attr("uuid").unwrap());
    let cf = ibcmd_1c_text::decode_base64_mime_lenient(
        &std::fs::read_to_string(path.join("configuration.cf.b64")).unwrap(),
    )
    .unwrap();
    let archive = decode_packed_archive(
        std::io::Cursor::new(&cf),
        ResourceLimits::for_input_bytes(cf.len() as u64),
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    archive
        .entries()
        .iter()
        .find(|entry| entry.name() == body_name)
        .unwrap_or_else(|| panic!("missing {name} body"))
        .payload()
        .to_vec()
}

#[test]
fn common_spreadsheet_and_schema_native_bodies_are_promoted_without_cache_changes() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for (case, id, set, fixture) in [
            (
                Case::Spreadsheet,
                0x10000a,
                "corpus-mxl-font-merge-values",
                "CovMxlFontValue06",
            ),
            (
                Case::Schema,
                0x10000b,
                "corpus-english-composition",
                "CovEnglishComposition",
            ),
        ] {
            let empty = mixed_input(profile, Some(case));
            let baseline = plan(&empty, &opts).unwrap();
            let mut input = empty;
            let name = format!("{}.0", Uuid::from_u128(id));
            let body = coverage_body(profile, set, fixture);
            input.staged_rows.insert(name.clone(), body.clone());
            regenerate_versions(&mut input);
            let original = input.staged_rows.clone();
            let result = plan(&input, &opts).unwrap();
            assert_eq!(input.staged_rows, original);
            assert_eq!(result.schema, baseline.schema);
            assert_eq!(result.names, baseline.names);
            for row in result.params.iter().filter(|row| row.name.ends_with(".si")) {
                let expected = baseline
                    .params
                    .iter()
                    .find(|expected| expected.name == row.name)
                    .unwrap();
                assert_eq!(
                    inflate(&row.bytes).unwrap(),
                    inflate(&expected.bytes).unwrap()
                );
            }
            assert!(result.asset_rows.contains(&name));

            let mut plain = inflate(&body).unwrap();
            plain[0] ^= 1;
            input
                .staged_rows
                .insert(name.clone(), deflate(&plain).unwrap());
            regenerate_versions(&mut input);
            assert!(
                plan(&input, &opts).is_err(),
                "{profile:?}/{fixture}: malformed header"
            );
            let mut trailing = body;
            trailing.push(42);
            input.staged_rows.insert(name, trailing);
            regenerate_versions(&mut input);
            assert!(
                plan(&input, &opts).is_err(),
                "{profile:?}/{fixture}: trailing compressed bytes"
            );
        }
    }
}

#[test]
fn initial_common_resources_bind_unique_interleaved_identities() {
    require_resources(Case::Mixed);
}

#[test]
fn initial_mixed_members_allocate_each_owner_before_the_next_owner() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = plan(
            &mixed_input(profile, Some(Case::Mixed)),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        for (identity, kind, expected) in [
            (1001, "Fld", 55),
            (10000, "VT", 56),
            (10000, "LineNo", 57),
            (10005, "Fld", 58),
            (2001, "Fld", 59),
            (20000, "VT", 60),
            (20000, "LineNo", 61),
            (20005, "Fld", 62),
        ] {
            assert_eq!(
                result
                    .names
                    .number_of(&Uuid::from_u128(identity).to_string(), kind),
                Some(expected),
                "{profile:?}/{identity}/{kind}"
            );
        }
    }
}

#[test]
fn initial_registry_follows_each_owners_declared_collection_order() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = mixed_input(profile, Some(Case::Mixed));
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let registry = result
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
            .unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
        for (kind, expected) in [
            ("Catalog", vec![1001, 10000, 10005, 900000]),
            ("Document", vec![2001, 900001, 20000, 20005]),
        ] {
            let owner = descriptor_names(&input, kind).remove(0);
            let start = registry
                .records
                .iter()
                .position(|record| record.uuid == owner)
                .unwrap();
            let actual = registry.records[start + 1..start + 5]
                .iter()
                .map(|record| record.uuid.clone())
                .collect::<Vec<_>>();
            let expected = expected
                .into_iter()
                .map(|value| Uuid::from_u128(value).to_string())
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{profile:?}/{kind}");
        }
    }
}

#[test]
fn initial_help_properties_follow_native_owner_then_form_lifecycle() {
    let mut mismatches = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for colliding in [false, true] {
            let mut input = mixed_input(profile, Some(Case::Mixed));
            let mut common = descriptor_names(&input, "CommonForm").remove(0);
            if colliding {
                let replacement = Uuid::from_u128(0x13).to_string();
                let root = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
                    &input.staged_rows["root"],
                )
                .unwrap();
                for key in [&root, &common] {
                    let plain =
                        String::from_utf8(inflate(&input.staged_rows[key]).unwrap()).unwrap();
                    input.staged_rows.insert(
                        key.clone(),
                        deflate(plain.replace(&common, &replacement).as_bytes()).unwrap(),
                    );
                }
                let descriptor = input.staged_rows.remove(&common).unwrap();
                input.staged_rows.insert(replacement.clone(), descriptor);
                let body = input.staged_rows.remove(&format!("{common}.0")).unwrap();
                input.staged_rows.insert(format!("{replacement}.0"), body);
                common = replacement;
                regenerate_versions(&mut input);
            }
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
                .find(|row| row.name == ibcmd_restructure::service_cache::rows::HELP_PROPS)
                .unwrap();
            let actual =
                ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::parse(
                    &inflate(&row.bytes).unwrap(),
                )
                .unwrap()
                .entries
                .into_iter()
                .map(|entry| entry.key)
                .collect::<Vec<_>>();
            let catalog = descriptor_names(&input, "Catalog").remove(0);
            let document = descriptor_names(&input, "Document").remove(0);
            let catalog_form = Uuid::from_u128(900000).to_string();
            let document_form = Uuid::from_u128(900001).to_string();
            let nil = Uuid::nil().to_string();
            let expected = match (profile, colliding) {
                (BootstrapProfile::Platform83, false) => {
                    vec![catalog, nil, document_form, catalog_form, document, common]
                }
                (BootstrapProfile::Platform83, true) => {
                    vec![catalog, nil, document_form, catalog_form, common, document]
                }
                (BootstrapProfile::Platform85, false) => {
                    vec![catalog, common, document, nil, document_form, catalog_form]
                }
                (BootstrapProfile::Platform85, true) => {
                    vec![catalog, document, nil, document_form, catalog_form, common]
                }
            };
            if actual != expected {
                mismatches.push(format!(
                    "{profile:?}/colliding={colliding}: {actual:?} != {expected:?}"
                ));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "native mixed property-map lifecycle differs: {}",
        mismatches.join("; ")
    );
}

pub(super) fn populated_input(profile: BootstrapProfile) -> BootstrapInput {
    use ibcmd_compiler_families::compiler::families::{assets::encode_picture, template_payload};
    let mut input = mixed_input(profile, Some(Case::Mixed));
    let image = ibcmd_core::asset::Asset::from_bytes(
        include_bytes!("../../../../tests/fixtures/1c-fixtures/coverage/8.3.27.2214/corpus-graphical-schema-image/input/bodies/pixel.png").to_vec(),
        "image/png",
    ).unwrap();
    for (id, bytes) in [
        (0x100, encode_picture(&image).unwrap()),
        (
            0x1000,
            template_payload::encode_text(b"text\0with byte \xff\r\n").unwrap(),
        ),
        (
            0x10,
            template_payload::encode_binary(b"\x00\x80\xffbinary\r\n").unwrap(),
        ),
    ] {
        input
            .staged_rows
            .insert(format!("{}.0", Uuid::from_u128(id)), bytes);
    }
    regenerate_versions(&mut input);
    input
}

#[test]
fn common_resource_payloads_are_validated_and_promoted_without_rewriting() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let empty = plan(&mixed_input(profile, Some(Case::Mixed)), &opts).unwrap();
        let input = populated_input(profile);
        let original = input.staged_rows.clone();
        let result = plan(&input, &opts).unwrap();
        assert_eq!(input.staged_rows, original);
        assert_eq!(result.schema, empty.schema);
        assert_eq!(result.names, empty.names);
        for row in result.params.iter().filter(|row| row.name.ends_with(".si")) {
            let baseline = empty
                .params
                .iter()
                .find(|before| before.name == row.name)
                .unwrap();
            assert_eq!(
                inflate(&row.bytes).unwrap(),
                inflate(&baseline.bytes).unwrap()
            );
        }
        for id in [0x100, 0x1000, 0x10] {
            assert!(
                result
                    .asset_rows
                    .contains(&format!("{}.0", Uuid::from_u128(id)))
            );
        }
    }
}

#[test]
fn corrupt_or_unbound_resource_bodies_fail_before_returning_a_plan() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = populated_input(profile);
        for id in [0x100, 0x1000, 0x10] {
            let name = format!("{}.0", Uuid::from_u128(id));
            for corrupt in 0..4 {
                let mut input = original.clone();
                let mut bytes = input.staged_rows.remove(&name).unwrap();
                match corrupt {
                    0 => bytes = vec![42],
                    1 => {
                        bytes.pop();
                    }
                    2 => bytes.push(42),
                    _ => {
                        input
                            .staged_rows
                            .insert(format!("{}.invalid", Uuid::from_u128(id)), bytes.clone());
                    }
                }
                input.staged_rows.insert(name.clone(), bytes);
                regenerate_versions(&mut input);
                let before = input.staged_rows.clone();
                assert!(
                    plan(&input, &opts).is_err(),
                    "{profile:?}/{name}/corruption={corrupt}"
                );
                assert_eq!(input.staged_rows, before);
            }
        }
        let mut unbound = original.clone();
        unbound
            .staged_rows
            .insert(format!("{}.0", Uuid::from_u128(0xdead)), vec![42]);
        regenerate_versions(&mut unbound);
        assert!(plan(&unbound, &opts).is_err());
        let mut missing_owner = original.clone();
        missing_owner
            .staged_rows
            .remove(&Uuid::from_u128(0x100).to_string());
        regenerate_versions(&mut missing_owner);
        assert!(plan(&missing_owner, &opts).is_err());
        let mut unlisted = original;
        let mut names = unlisted.staged_rows.keys().cloned().collect::<Vec<_>>();
        names.retain(|name| name != &format!("{}.0", Uuid::from_u128(0x100)));
        unlisted.staged_rows.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        );
        assert!(plan(&unlisted, &opts).is_err());
    }
}

#[test]
fn resource_descriptors_reject_unknown_envelopes_reserved_fields_and_header_records() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row_strict, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = populated_input(profile);
        for id in [0x100, 0x1000, 0x10] {
            let name = Uuid::from_u128(id).to_string();
            for corrupt in 0..11 {
                let mut input = original.clone();
                let mut tree =
                    parse_row_strict(&inflate(&input.staged_rows[&name]).unwrap()).unwrap();
                let Brace::List(root) = &mut tree else {
                    unreachable!()
                };
                match corrupt {
                    0 => root[0] = Brace::num(999),
                    1 => root[2] = Brace::num(1),
                    2 => root.push(Brace::num(0)),
                    _ => {
                        let Brace::List(record) = &mut root[1] else {
                            unreachable!()
                        };
                        if corrupt == 10 {
                            record[2] = Brace::num(999);
                        } else if corrupt == 3 {
                            record[0] = Brace::num(999);
                        } else if corrupt == 4 {
                            record.push(Brace::num(0));
                        } else {
                            let Brace::List(header) = &mut record[1] else {
                                unreachable!()
                            };
                            match corrupt {
                                5 => header[5] = Brace::num(1),
                                6 => header[3] = Brace::List(vec![Brace::num(999)]),
                                7 => header[7] = Brace::uuid(&Uuid::from_u128(0x123).to_string()),
                                8 => header[2] = Brace::num(0),
                                _ => {
                                    let Brace::List(identity) = &mut header[1] else {
                                        unreachable!()
                                    };
                                    identity[1] = Brace::num(1);
                                }
                            }
                        }
                    }
                }
                input
                    .staged_rows
                    .insert(name.clone(), deflate(&serialize_row(&tree)).unwrap());
                regenerate_versions(&mut input);
                assert!(
                    plan(&input, &opts).is_err(),
                    "{profile:?}/{name}/corruption={corrupt}"
                );
            }
            for lexical in 0..2 {
                let mut input = original.clone();
                let mut bytes = inflate(&input.staged_rows[&name]).unwrap();
                if lexical == 0 {
                    let comma = bytes.iter().position(|b| *b == b',').unwrap();
                    bytes[comma] = b' ';
                } else {
                    bytes.extend_from_slice(b"{0}");
                }
                input
                    .staged_rows
                    .insert(name.clone(), deflate(&bytes).unwrap());
                assert!(plan(&input, &opts).is_err());
            }
        }
    }
}

#[test]
fn resource_identity_aliases_and_wrong_codec_owners_are_refused() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = populated_input(profile);
        let old = Uuid::from_u128(0x100).to_string();
        let identity = Uuid::from_u128(0xabc123).to_string();
        let root = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
            &input.staged_rows["root"],
        )
        .unwrap();
        for key in [&root, &old] {
            let plain = String::from_utf8(inflate(&input.staged_rows[key]).unwrap()).unwrap();
            input.staged_rows.insert(
                key.clone(),
                deflate(plain.replace(&old, &identity).as_bytes()).unwrap(),
            );
        }
        let descriptor = input.staged_rows.remove(&old).unwrap();
        input.staged_rows.insert(identity.clone(), descriptor);
        let body = input.staged_rows.remove(&format!("{old}.0")).unwrap();
        input.staged_rows.insert(format!("{identity}.0"), body);
        regenerate_versions(&mut input);
        plan(&input, &opts).expect("a clean unique hexadecimal resource identity is valid");
        for key in [&identity, &format!("{identity}.0")] {
            let mut alias = input.clone();
            assert_ne!(*key, key.to_ascii_uppercase());
            alias
                .staged_rows
                .insert(key.to_ascii_uppercase(), alias.staged_rows[key].clone());
            assert!(plan(&alias, &opts).is_err());
        }
        let mut wrong_owner = input;
        let picture = format!("{identity}.0");
        let binary = format!("{}.0", Uuid::from_u128(0x10));
        let picture_bytes = wrong_owner.staged_rows[&picture].clone();
        let binary_bytes = wrong_owner.staged_rows[&binary].clone();
        wrong_owner.staged_rows.insert(picture, binary_bytes);
        wrong_owner.staged_rows.insert(binary, picture_bytes);
        assert!(plan(&wrong_owner, &opts).is_err());
    }
}

#[test]
fn same_family_resource_name_aliases_are_refused_but_distinct_families_are_valid() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = populated_input(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let binary = Uuid::from_u128(0x10).to_string();
        for alias in ["ResourceText", "resourcetext"] {
            let mut input = original.clone();
            let plain = String::from_utf8(inflate(&input.staged_rows[&binary]).unwrap()).unwrap();
            input.staged_rows.insert(
                binary.clone(),
                deflate(plain.replace("ResourceBinary", alias).as_bytes()).unwrap(),
            );
            regenerate_versions(&mut input);
            if plan(&input, &opts).is_ok() {
                accepted.push(format!("{profile:?}/{alias}"));
            }
        }
        let mut distinct = original;
        let plain = String::from_utf8(inflate(&distinct.staged_rows[&binary]).unwrap()).unwrap();
        distinct.staged_rows.insert(
            binary.clone(),
            deflate(
                plain
                    .replace("ResourceBinary", "ResourcePicture")
                    .as_bytes(),
            )
            .unwrap(),
        );
        regenerate_versions(&mut distinct);
        plan(&distinct, &opts).expect("the same name is legal in distinct resource families");
    }
    assert!(
        accepted.is_empty(),
        "accepted ambiguous resource identities: {}",
        accepted.join("; ")
    );
}
