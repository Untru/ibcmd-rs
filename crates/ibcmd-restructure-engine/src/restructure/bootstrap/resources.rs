//! Complete common resource descriptors and owner-bound payloads.

use super::ServiceRow;
use crate::restructure::{caches::facts::ObjectFacts, names::deflate};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::bodies::{dcs_frame, mxl};
use ibcmd_compiler_families::compiler::families::{
    assets::{
        SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, analyze_help_search_plaintext,
        verify_picture_source,
    },
    template_payload,
};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, ObjectXml,
    bodies_flowchart::{
        GraphicalLayout, is_graphical_schema_template, validate_graphical_template,
    },
    bodies_rows::body_row_suffix,
    brace::{NIL_UUID, parse_row_strict},
    common::{Header, Template, validate_registry_identity},
    compile_object, descriptor_for_dialect,
    export::{ExportContext, decode_object, write_document},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::{
        ConfigurationVersions, inflate_complete_row, inflate_complete_row_bounded,
    },
    help_search::{self, HelpDocument},
    service_cache::{
        self as protocol, COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND, ScalarTemplateKind,
    },
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub(super) enum Body {
    Picture,
    Template(ScalarTemplateKind),
    Spreadsheet,
    CompositionSchema,
    GraphicalSchema(GraphicalLayout),
    DescriptorOnly,
}

/// Require complete AST identity via the typed descriptor's inverse writer.
/// This refuses all unknown envelopes, fields and malformed reserved values,
/// even if the older exporter could project them into a valid XML document.
pub(super) fn decode(
    kind: &str,
    blob: &[u8],
    context: &ExportContext,
    graphical_layout: GraphicalLayout,
) -> Result<(Header, Body)> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let xml = write_document(&decode_object(kind, &tree, context)?, &context.version);
    let document = MetadataXml::parse(xml.as_bytes())?;
    let element = document.object()?;
    let properties = element
        .child("Properties")
        .context("common resource properties")?;
    let object = ObjectXml {
        element,
        kind,
        uuid: element
            .attr("uuid")
            .context("common resource UUID")?
            .to_owned(),
        name: properties
            .child_text("Name")
            .context("common resource name")?
            .to_owned(),
        path: Path::new(""),
    };
    let standalone = DescriptorContext::standalone(&context.version);
    let (header, body) = match kind {
        COMMON_PICTURE_KIND => {
            let recompiled = compile_object(&object, &standalone)?;
            ensure!(
                descriptor_for_dialect(recompiled, &context.version) == tree,
                "common picture has an unrepresented descriptor field"
            );
            (Header::of(&object)?, Body::Picture)
        }
        COMMON_TEMPLATE_KIND => {
            let template = Template::from_xml(&object)?;
            let recompiled = compile_object(&object, &standalone)?;
            ensure!(
                descriptor_for_dialect(recompiled, &context.version) == tree,
                "common template has an unrepresented descriptor field"
            );
            let body = if mxl::SpreadsheetTemplate::matches_native_code(template.template_type) {
                Body::Spreadsheet
            } else if dcs_frame::CompositionSchemaTemplate::matches_native_code(
                template.template_type,
            ) {
                Body::CompositionSchema
            } else if is_graphical_schema_template(element) {
                Body::GraphicalSchema(graphical_layout)
            } else if protocol::DescriptorOnlyTemplate::matches_native_code(template.template_type)
            {
                Body::DescriptorOnly
            } else {
                Body::Template(ScalarTemplateKind::from_native_code(template.template_type).context(
                    "initial common template body/service generation for this kind is not implemented",
                )?)
            };
            (template.header, body)
        }
        _ => bail!("not an admitted common resource"),
    };
    validate_registry_identity(&header.name, &header.synonym)?;
    ensure!(
        ibcmd_1c_text::is_source_path_segment(&header.name),
        "common resource name is not representable"
    );
    Ok((header, body))
}

pub(super) fn validate(kind: &str, body: Body, suffix: &str, blob: &[u8]) -> Result<()> {
    match body {
        Body::Picture => {
            let route = SourceAssetRegistry
                .route_by_suffix(kind, suffix)
                .context("picture row is not a declared source-asset route")?;
            ensure!(
                route.role() == SourceAssetRole::Picture
                    && route.codec() == SourceAssetCodec::Picture,
                "initial picture asset role is unsupported"
            );
            verify_picture_source(blob)?;
        }
        Body::DescriptorOnly => bail!("this template type is supported only without a body"),
        Body::GraphicalSchema(layout) => {
            ensure!(
                kind == COMMON_TEMPLATE_KIND && Some(suffix) == body_row_suffix(kind),
                "graphical schema has an undeclared body suffix"
            );
            validate_graphical_template(&inflate_complete_row(blob)?, layout)?;
        }
        Body::CompositionSchema => {
            ensure!(
                kind == COMMON_TEMPLATE_KIND && Some(suffix) == body_row_suffix(kind),
                "data composition schema has an undeclared body suffix"
            );
            dcs_frame::verify_publication(&inflate_complete_row(blob)?)?;
        }
        Body::Spreadsheet => {
            ensure!(
                kind == COMMON_TEMPLATE_KIND && Some(suffix) == body_row_suffix(kind),
                "spreadsheet row has an undeclared body suffix"
            );
            mxl::verify_publication(inflate_complete_row(blob)?)?;
        }
        Body::Template(template) => {
            ensure!(
                Some(suffix) == body_row_suffix(kind),
                "template row has an undeclared body suffix"
            );
            match template {
                ScalarTemplateKind::Text => {
                    template_payload::verify_text_source(blob)?;
                }
                ScalarTemplateKind::Binary => {
                    template_payload::verify_binary_source(blob)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn has_help(staged: &BTreeMap<String, &Vec<u8>>, kind: &str, owner: &str) -> bool {
    SourceAssetRegistry
        .route(kind, SourceAssetRole::Help)
        .is_some_and(|route| staged.contains_key(&format!("{owner}{}", route.suffix())))
}

/// Build the literal index from the same staged Help bodies and version IDs
/// that the transaction promotes to Config. Linguistic expansion is separate.
pub(super) fn plan_initial_help_search<'a>(
    existing_files: &BTreeMap<String, &Vec<u8>>,
    staged: &BTreeMap<String, &Vec<u8>>,
    objects: impl IntoIterator<Item = &'a ObjectFacts>,
    language_codes: &BTreeMap<String, String>,
    default_language_uuid: &str,
    versions: &ConfigurationVersions,
    mut remaining: BTreeSet<String>,
) -> Result<Vec<ServiceRow>> {
    let default_language = language_codes.get(default_language_uuid);
    ensure!(
        default_language.is_some() || default_language_uuid == NIL_UUID,
        "default HelpSearch language has no descriptor"
    );
    let mut sources = Vec::new();
    for facts in objects {
        let Some(route) = SourceAssetRegistry.route(&facts.kind, SourceAssetRole::Help) else {
            continue;
        };
        let name = format!("{}{}", facts.uuid, route.suffix());
        let Some(body) = staged.get(&name) else {
            continue;
        };
        ensure!(remaining.remove(&name), "unbound initial Help body {name}");
        let pages = analyze_help_search_plaintext(&inflate_complete_row(body)?)?;
        let version = versions
            .entries
            .get(&name)
            .context("HelpSearch body has no version")?;
        let version = Uuid::parse_str(version)?;
        // Native CF load may leave an unversioned trailing Help asset. The
        // body remains in the configuration, but the initial master index
        // has no document until the asset obtains a real fingerprint.
        if version.is_nil() {
            continue;
        }
        let version_le = version.to_bytes_le();
        let label = protocol::help_search_kind_label(&facts.kind)
            .context("HelpSearch owner kind has no measured display label")?;
        let synonym = facts.synonym.iter().find(|(language, text)| {
            default_language.is_some_and(|default| language == default) && !text.is_empty()
        });
        let name = synonym.map_or(facts.name.as_str(), |(_, text)| text.as_str());
        let fallback_title = format!("{label} {name}")
            .replace("\r\n", " ")
            .replace(['\r', '\n', '\t'], " ");
        sources.push((
            version_le,
            protocol::help_search_document_url(&facts.uuid),
            fallback_title,
            pages,
        ));
    }
    ensure!(remaining.is_empty(), "HelpSearch body has no indexed owner");
    ensure!(
        !language_codes.is_empty(),
        "HelpSearch requires a declared language"
    );
    let mut rows = Vec::new();
    for language in language_codes.values().collect::<BTreeSet<_>>() {
        let mut documents = Vec::with_capacity(sources.len());
        for (at, (version_le, url, fallback_title, pages)) in sources.iter().enumerate() {
            let mut positions = BTreeMap::<String, Vec<u32>>::new();
            let page = pages.get(language);
            if let Some(page) = page {
                for (position, literal) in page.literals.iter().enumerate() {
                    positions
                        .entry(literal.clone())
                        .or_default()
                        .push(u32::try_from(position)?);
                }
            }
            documents.push(HelpDocument {
                id: u32::try_from(at + 1)?,
                version_le: *version_le,
                url: url.clone(),
                title: page
                    .and_then(|page| page.title.as_ref())
                    .unwrap_or(fallback_title)
                    .clone(),
                positions,
            });
        }
        let index = help_search::encode(&documents)?;
        let names = protocol::help_search_file_names(language);
        let payloads = [index.documents, index.postings, index.vocabulary];
        if !publish_help_index(existing_files, &names, &payloads)? {
            continue;
        }
        for (name, payload) in names.into_iter().zip(payloads) {
            rows.push(ServiceRow {
                name,
                bytes: deflate(&payload)?,
            });
        }
    }
    Ok(rows)
}

/// Initial publication owns no previous configuration. Accept all three
/// empty streams as an initialized index, and leave identical streams
/// byte-for-byte intact (including their compression and timestamps).
fn publish_help_index(
    existing_files: &BTreeMap<String, &Vec<u8>>,
    names: &[String; 3],
    payloads: &[Vec<u8>; 3],
) -> Result<bool> {
    let stored = names
        .each_ref()
        .map(|name| existing_files.get(&name.to_ascii_lowercase()));
    if stored.iter().all(Option::is_none) {
        return Ok(true);
    }
    let mut empty = true;
    let mut identical = true;
    for (stream, expected) in stored.into_iter().zip(payloads) {
        let stream = stream.context("incomplete existing HelpSearch index")?;
        let bytes = inflate_complete_row_bounded(stream, expected.len())
            .context("invalid existing HelpSearch stream")?;
        empty &= bytes.is_empty();
        identical &= bytes == *expected;
    }
    ensure!(
        empty || identical,
        "existing HelpSearch index differs from staged Help"
    );
    Ok(!identical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::names::deflate;

    #[test]
    fn graphical_publication_requires_projectable_retained_root() {
        use super::super::{BootstrapProfile::Platform83, RetainedTemplates};
        use ibcmd_metadata_model::metadata_model::{
            DescriptorContext, compile_descriptor, root::ConfigurationShape,
        };
        use std::sync::Arc;
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/tiny-source");
        let configuration = std::fs::read_to_string(source.join("Configuration.xml"))
            .unwrap()
            .replace(
                "<CompatibilityMode>Version8_5_1",
                "<CompatibilityMode>Version8_3_27",
            )
            .replace(
                "<CommonModule>ФайловаяБазаПроверка</CommonModule>",
                "<CommonTemplate>Drawing</CommonTemplate>",
            );
        let language = std::fs::read_to_string(source.join("Languages/English.xml")).unwrap();
        let drawing = format!(
            r#"{}<CommonTemplate uuid="00000000-0000-0000-0000-000000000022"><Properties><Name>Drawing</Name><Synonym/><Comment/><TemplateType>GraphicalSchema</TemplateType></Properties></CommonTemplate></MetaDataObject>"#,
            language.split_once("<Language ").unwrap().0
        );
        let validate = |configuration: &str, omit_language: bool, duplicate: bool| {
            let files = [
                ("Configuration.xml", configuration),
                ("Languages/English.xml", &language),
                ("CommonTemplates/Drawing.xml", &drawing),
            ]
            .map(|(name, xml)| (source.join(name), Arc::new(xml.as_bytes().to_vec())));
            let compiler = DescriptorContext::with_closed_files(
                &source,
                "2.21",
                &files,
                ConfigurationShape::V76,
            )
            .unwrap();
            let mut root = None;
            let mut descriptors = BTreeMap::new();
            for entry in compiler.index.objects.values() {
                let (_, xml) = files.iter().find(|(path, _)| path == &entry.path).unwrap();
                let descriptor =
                    compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap();
                if entry.kind == "Configuration" {
                    root = Some(parse_row_strict(&descriptor).unwrap());
                } else if entry.kind != "Language" || !omit_language {
                    descriptors.insert(entry.uuid.clone(), descriptor);
                }
            }
            let retained = RetainedTemplates::new(Platform83, 80327).unwrap();
            assert_eq!(retained.layout, GraphicalLayout::Legacy);
            let mut root = root.unwrap();
            if duplicate {
                use ibcmd_restructure::brace::Brace;
                fn repeat_drawing(node: &mut Brace) -> bool {
                    let Brace::List(values) = node else {
                        return false;
                    };
                    if let [_, count, child] = values.as_mut_slice()
                        && child.as_atom() == Some("00000000-0000-0000-0000-000000000022")
                    {
                        *count = Brace::num(2);
                        let repeated = child.clone();
                        values.push(repeated);
                        return true;
                    }
                    values.iter_mut().any(repeat_drawing)
                }
                assert!(repeat_drawing(&mut root));
            }
            retained.bind_reimport_root(&root, &descriptors)
        };
        let verified = validate(&configuration, false, false).unwrap();
        assert_eq!(verified.context.version, "2.20");
        assert_eq!(verified.layout, GraphicalLayout::Through85);
        assert!(validate(&configuration, true, false).is_err());
        let invalid = validate(&configuration, false, true)
            .err()
            .expect("duplicate Drawing");
        assert!(format!("{invalid:#}").contains("duplicate retained metadata identity"));
        let caption = configuration.replace("<Caption/>", "<Caption><v8:item><v8:lang>en</v8:lang><v8:content>Caption</v8:content></v8:item></Caption>");
        assert!(validate(&caption, false, false).is_err());
    }

    #[test]
    fn graphical_publication_rejects_newer_color_and_font_storage_on_83() {
        use ibcmd_metadata_model::metadata_model::{
            brace::serialize_row, common::up_convert_primitives_8_5_1,
        };
        let plain = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/native-evidence/8.3.27.2214/graphical-scheme-do/raw/",
            "ШаблонЭлементаДекорация.scheme.txt"
        ));
        let mut converted = parse_row_strict(plain.as_bytes()).unwrap();
        up_convert_primitives_8_5_1(&mut converted);
        let modern = deflate(&serialize_row(&converted)).unwrap();
        let suffix = body_row_suffix(COMMON_TEMPLATE_KIND).unwrap();
        use super::super::BootstrapProfile;
        let verify = |target: BootstrapProfile, blob: &[u8]| {
            let context = target.context(80327).unwrap();
            let body = Body::GraphicalSchema(GraphicalLayout::for_target(&context));
            validate(COMMON_TEMPLATE_KIND, body, suffix, blob)
        };
        assert!(verify(BootstrapProfile::Platform83, &modern).is_err());
        verify(BootstrapProfile::Platform85, &modern).unwrap();
        verify(
            BootstrapProfile::Platform85,
            &deflate(plain.as_bytes()).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn graphical_publication_validates_only_the_declared_compressed_body() {
        let plain = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/native-evidence/8.3.27.2214/graphical-scheme-do/raw/",
            "ШаблонЭлементаДекорация.scheme.txt"
        ));
        let blob = deflate(plain.as_bytes()).unwrap();
        let suffix = body_row_suffix(COMMON_TEMPLATE_KIND).unwrap();
        let verify = |raw: &[u8]| {
            validate(
                COMMON_TEMPLATE_KIND,
                Body::GraphicalSchema(GraphicalLayout::Legacy),
                suffix,
                raw,
            )
        };
        verify(&blob).unwrap();
        assert!(
            validate(
                COMMON_PICTURE_KIND,
                Body::GraphicalSchema(GraphicalLayout::Legacy),
                suffix,
                &blob
            )
            .is_err()
        );
        assert!(
            validate(
                COMMON_TEMPLATE_KIND,
                Body::GraphicalSchema(GraphicalLayout::Legacy),
                "1",
                &blob
            )
            .is_err()
        );
        for bytes in [&blob, &deflate(b"").unwrap()] {
            assert!(validate(COMMON_TEMPLATE_KIND, Body::DescriptorOnly, suffix, bytes).is_err());
        }
        assert!(verify(&blob[..blob.len() - 1]).is_err());
        assert!(verify(&[blob.as_slice(), blob.as_slice()].concat()).is_err());
        let flat = plain.replace(['\r', '\n'], "");
        verify(&deflate(flat.as_bytes()).unwrap()).unwrap();
        for (before, after) in [
            ("{5,", "{6,"),
            ("{{1,", "{{0,"),
            ("20,20,3,6,", "20,20,3,7,"),
            (r#"7,{"N",10}"#, r#"6,{"N",10}"#),
            (r#"7,{"N",10}"#, r#"7,{"S","10"}"#),
            (r#"7,{"N",10}"#, r#"30,{"N",10}"#),
            ("},1,0,{{4,", "},2,0,{{4,"),
            ("},1,0,{{4,", "},1,3,{{4,"),
            ("{{4,0,", "{{4,-1,"),
            (r#""Декорация",0}"#, r#""..",0}"#),
            (r#"{1,1,{"ru""#, r#"{1,2,{"ru""#),
            ("{3,4,{0}}", "{4,4,{0},4}"),
            ("{-22}", "{-23}"),
            ("{7,3,0,1,100}", "{7,3,0,1,99}"),
            ("1,1,1,0,0,0,0,0}", "1,1,1,0,0,0,0,1}"),
            ("-1,-1,1,0,", "-1,-1,0,0,"),
            (",0,11,0,0}", ",0,11,0,1}"),
            (",0,11,0,0}", ",1,11,0,0}"),
            ("Декорация", "bad\0title"),
            ("Декорация", "bad\u{fffe}title"),
            ("}}},1}", "}}},0}"),
            ("}}},1}", "}}},1}x"),
            ("{0}", "{{{{{{{{0}}}}}}}}"),
            ("{5,", "{5,,"),
        ] {
            let broken = flat.replacen(before, after, 1);
            assert_ne!(broken, flat);
            assert!(
                verify(&deflate(broken.as_bytes()).unwrap()).is_err(),
                "{after}"
            );
        }
        let (head, tail) = flat.split_once("},1,0,{{4,").unwrap();
        let tail = tail.strip_suffix(",1}").unwrap();
        let pair = |second: &str| format!("{head}}},2,0,{{{{4,{tail},0,{{{{4,{second},2}}");
        let another = tail.replace("Декорация", "Another");
        let renumber = |tail: &str| tail.replacen("0,{1,", "1,{1,", 1);
        verify(&deflate(pair(&renumber(&another)).as_bytes()).unwrap()).unwrap();
        for second in [another, renumber(tail)] {
            assert!(verify(&deflate(pair(&second).as_bytes()).unwrap()).is_err());
        }
    }

    #[test]
    fn composition_publication_checks_every_document_and_exact_deflate() {
        let plain = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/native-evidence/8.3.27.2214/dcs-core/raw/",
            "f4db0f6c-34f4-4449-995d-6265516e5fa8.0.bin"
        ));
        let compressed = deflate(plain).unwrap();
        let suffix = body_row_suffix(COMMON_TEMPLATE_KIND).unwrap();
        let verify =
            |raw: &[u8]| validate(COMMON_TEMPLATE_KIND, Body::CompositionSchema, suffix, raw);
        verify(&compressed).unwrap();
        assert!(
            validate(
                COMMON_PICTURE_KIND,
                Body::CompositionSchema,
                suffix,
                &compressed
            )
            .is_err()
        );
        assert!(
            validate(
                COMMON_TEMPLATE_KIND,
                Body::CompositionSchema,
                "other",
                &compressed
            )
            .is_err()
        );
        assert!(verify(&[compressed.as_slice(), b"\0"].concat()).is_err());
        assert!(verify(&compressed[..compressed.len() - 1]).is_err());
        let refuse = |buf: &[u8]| assert!(verify(&deflate(buf).unwrap()).is_err());
        for pos in [0, 4, 8, 16, 24] {
            let mut changed = *plain;
            changed[pos] ^= 1;
            refuse(&changed);
        }
        let frames = dcs_frame::read_native_dcs_ranges(plain).unwrap();
        for range in &frames {
            let mut changed = *plain;
            changed[range.start] = b' ';
            refuse(&changed);
        }
        refuse(&plain[frames[0].clone()]);
        refuse(&plain[..frames[2].start]);
        refuse(&[plain.as_slice(), b"<another/>"].concat());
        let xml = std::str::from_utf8(&plain[frames[0].start..]).unwrap();
        for (original, other) in [
            ("settingsVariant", "settingsVarianX"),
            ("Settings", "Settingx"),
            ("/settings\"", "/sEttings\""),
            ("SchemaFile", "SchemaList"),
        ] {
            let altered = xml.replace(original, other);
            assert_ne!(xml, altered);
            let raw = [&plain[..frames[0].start], altered.as_bytes()].concat();
            refuse(&raw);
        }
    }

    #[test]
    fn spreadsheet_publication_binds_revision_one_to_the_short_document_tail() {
        let plain = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../tests/fixtures/1c-fixtures/coverage/8.3.27.2214/corpus-legacy-cf-v81-envelope/input/mxl_rev1.bin",
        )).unwrap();
        let verify = |bytes: &[u8]| {
            validate(
                COMMON_TEMPLATE_KIND,
                Body::Spreadsheet,
                "0",
                &deflate(bytes).unwrap(),
            )
        };
        verify(&plain).unwrap();
        assert!(mxl::decode_evidenced_mxl(&deflate(&plain).unwrap()).is_err());
        let text = String::from_utf8(plain).unwrap();
        for slots in ["},6,9,0,0,0,0,0,1,0,1,", "},0,0,0,0,0,0,1,0,1,0,"] {
            let changed = text.replace("},0,0,0,0,0,0,0,1,0,1,", slots);
            assert!(changed != text);
            verify(changed.as_bytes()).unwrap();
            let rectangle = changed.replace("{0,-1,-1,-1,-1,", "{3,0,0,3,8,");
            assert!(rectangle != changed);
            assert!(
                verify(rectangle.as_bytes()).is_err(),
                "lost print fields {slots}"
            );
        }
        let mut accepted = Vec::new();
        for (from, to) in [
            ("\x01\0\x01\0", "\x01\0\x06\0"),
            ("\x01\0\x01\0", "\x01\0\x0c\0"),
            ("{8,1,1,", "{8,1,6,"),
            ("{8,1,1,", "{8,1,12,"),
            ("\"English\"}", "\"English\",0}"),
            ("\"English\"}", "{0}}"),
            ("\"ru\",\"ru\"", "0,\"ru\""),
            ("\"ru\",\"ru\"", "\"ru\",{0}"),
            ("\"ru\",1,2,", "\"ru\",0,2,"),
            ("\"ru\",1,2,", "\"ru\",\"1\",2,"),
            ("\"ru\",1,2,", "\"ru\",1,1,"),
            (",\"en\",\"English\"", ",0,\"English\""),
            (",\"en\",\"English\"", ",\"en\",{1}"),
            ("{0,6,6,", "{0,5,6,"),
            (r#"{"N",1000}"#, r#"{"S","1000"}"#),
            ("{0,-1,-1,-1,-1,", "{0,-1,-1,-1,"),
            ("{0,-1,-1,-1,-1,", "{0,-1,-1,-1,{1},"),
            ("{0,-1,-1,-1,-1,", "{0,-1,-1,8,-1,"),
            ("{0,-1,-1,-1,-1,", "{3,0,0,3,8,"),
            ("{0,-1,-1,-1,-1,", "{4,-1,-1,-1,-1,"),
            ("{0,-1,-1,-1,-1,", "{3,-1,-1,{1},-1,"),
            ("{0,-1,-1,-1,-1,", "{0,-1,-1,-1,-1,0,"),
            ("{0,-1,-1,-1,-1,00000000-", "{0,-1,-1,-1,-1,invalid-"),
            ("{0,-1,-1,-1,-1,00000000-", "{0,-1,-1,-1,-1,00000001-"),
            ("},0,0,0,0,0,0,0,1,0,1,", "},0,0,1,0,0,0,0,1,0,1,"),
            ("},0,0,0,0,0,0,0,1,0,1,", "},0,0,0,1,0,0,0,1,0,1,"),
            ("},0,0,0,0,0,0,0,1,0,1,", "},0,0,0,0,1,0,0,1,0,1,"),
            ("},0,0,0,0,0,0,0,1,0,1,", "},0,0,0,0,0,1,0,1,0,1,"),
            ("},0,0,0,0,0,0,0,1,0,1,", "},0,0,0,0,0,0,-1,1,0,1,"),
            ("{-3}\n},0,0,0}", "{-3}\n},0,0}"),
            ("{-3}\n},0,0,0}", "{-3}\n},0,1,0}"),
            ("{-3}\n},0,0,0}", "{-3}\n},0,0,1}"),
            ("{-3}\n},0,0,0}", "{-3}\n},0,0,0,\"\",0}"),
        ] {
            let bad = text.replace(from, to);
            assert!(bad != text, "absent mutation pattern {from}");
            if verify(bad.as_bytes()).is_ok() {
                accepted.push(to);
            }
        }
        assert!(
            accepted.is_empty(),
            "accepted malformed values {accepted:?}"
        );
    }

    #[test]
    fn spreadsheet_publication_requires_the_legacy_envelope_and_layout_together() {
        let header = b"MOXCEL\0\x08\0\x01\0\x06\0";
        let text = concat!(
            r#"{8,1,6,{"en","en",0,1,"en","English","English"},{1,0},{0},0,"#,
            "{0,0},{0,0},{0,0},{0,0},{0,0},{0,0},1,2,0,",
            "{2,0,00000000-0000-0000-0000-000000000000,0},1,0,0,5,0,0,0,0,0,",
            r#"{0},{0},{0},{0},"",{{0,1,6,{"N",1000}}},"#,
            "{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},",
            r#"0,0,0,0,0,0,0,1,0,1,0,1,{6,0,0,100,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1},"#,
            r#"0,0,0,2,{3,3,{-1}},{3,3,{-3}},0,0,0,"",0,"#,
            r#"{2,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,"",0,0,0,0,0,0},{0},0}"#
        );
        let verify = |head: &[u8], value: &str| {
            let bytes = [head, b"\xef\xbb\xbf", value.as_bytes()].concat();
            validate(
                COMMON_TEMPLATE_KIND,
                Body::Spreadsheet,
                "0",
                &deflate(&bytes).unwrap(),
            )
        };
        verify(header, text).unwrap();
        assert!(verify(mxl::SpreadsheetTemplate::HEADER, text).is_err());
        for (before, after) in [
            ("{8,1,6,", "{8,1,12,"),
            (r#""English"}"#, r#""English",0}"#),
            ("{2,0,0,100,", "{3,0,0,100,"),
            ("{0},0}", "{0},0,0,0,1,0,0,0}"),
            ("{0},0}", "{0}}"),
        ] {
            let broken = text.replacen(before, after, 1);
            assert_ne!(broken, text);
            assert!(verify(header, &broken).is_err(), "{before}");
        }
    }

    #[test]
    fn spreadsheet_publication_rejects_foreign_or_incomplete_rows() {
        let plain = [
            mxl::SpreadsheetTemplate::HEADER,
            b"\xef\xbb\xbf",
            br#"{8,1,12,{"en","en",0,1,"en","English","English",0},0,0,1,0,0,0}"#,
        ]
        .concat();
        assert!(mxl::verify_publication(plain).is_err());
        // Synthetic one-row sheet with two cells, a column set and two palette entries.
        let plain = [
            mxl::SpreadsheetTemplate::HEADER, b"\xef\xbb\xbf",
            concat!(
               r#"{8,1,12,{"en","en",0,1,"en","English","English",0},{128,72},{0},0,"#,
               "{0,0},{0,0},{0,0},{0,0},{0,0},{0,0},0,2,1,0,0,2,0,",
               r#"{16,0,{1,1,{"en","Hello"}},0},2,{16,0,{1,1,{"","Name"}},0},"#,
               "{3,0,00000000-0000-0000-0000-000000000000,0},0,0,0,0,0,0,0,0,0,",
               r#"{0},{0},{0},{0},"",{{0,0}},{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},"#,
               r#"0,0,0,0,0,0,0,1,0,1,0,0,0,0,0,2,{3,3,{-1}},{3,3,{-3}},0,0,0,"",0,"#,
               r#"{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,"",0,0,0,0,0,0,0},{0},0,0,0,1,0,0,0}"#
            ).as_bytes(),
        ].concat();
        let blob = deflate(&plain).unwrap();
        let validate_sheet =
            |body: &[u8]| validate(COMMON_TEMPLATE_KIND, Body::Spreadsheet, "0", body);
        validate_sheet(&blob).unwrap();
        assert!(validate(COMMON_PICTURE_KIND, Body::Spreadsheet, "0", &blob).is_err());
        assert!(validate(COMMON_TEMPLATE_KIND, Body::Spreadsheet, "1", &blob).is_err());
        let mut trailing = blob.clone();
        trailing.push(0);
        assert!(validate_sheet(&trailing).is_err());
        assert!(validate_sheet(&blob[..blob.len() - 1]).is_err());
        let text = String::from_utf8(plain).unwrap();
        let columns = "{3,0,00000000-0000-0000-0000-000000000000,0},0,0,0";
        let cell = r#"{16,0,{1,1,{"en","Hello"}},0}"#;
        let mut accepted = Vec::new();
        for (key, from, to) in [
            (
                "row format",
                ",0,2,1,0,0,2,0,",
                ",0,2,1,0,18446744073709551615,2,0,",
            ),
            (
                "column format",
                columns,
                "{3,18446744073709551615,00000000-0000-0000-0000-000000000000,0},0,0,0",
            ),
            ("printer type", "{{0,0}}", r#"{{0,1,14,{"N",1}}}"#),
            ("margin type", "{{0,0}}", r#"{{0,1,6,{"S","0"}}}"#),
            ("duplex type", "{{0,0}}", r#"{{0,1,19,{"N",3}}}"#),
            ("printer count", "{{0,0}}", "{{0,1}}"),
            (
                "printer duplicate",
                "{{0,0}}",
                r#"{{0,2,6,{"N",1000},6,{"N",600}}}"#,
            ),
            ("printer outer", "{{0,0}}", "{{0,0},1}"),
            ("UUID", columns, "{3,0,garbage,0},0,0,0"),
            (
                "default set",
                columns,
                "{3,0,11111111-1111-1111-1111-111111111111,0},0,0,0",
            ),
            (
                "columns index",
                columns,
                "{3,0,00000000-0000-0000-0000-000000000000,0},0,0,1,0,0",
            ),
            (
                "extra set",
                columns,
                "{3,0,00000000-0000-0000-0000-000000000000,0},0,1,{3,0,00000000-0000-0000-0000-000000000000,0},0",
            ),
            ("mask", cell, "{128,0}"),
            ("missing text", cell, "{16,0}"),
            ("text count", cell, r#"{16,0,{1,2,{"en","Hello"}},0}"#),
            ("extra member", cell, r#"{16,0,{1,1,{"en","Hello"}},0,0}"#),
        ] {
            let broken = text.replacen(from, to, 1);
            assert_ne!(broken, text);
            if validate_sheet(&deflate(broken.as_bytes()).unwrap()).is_ok() {
                accepted.push(key);
            }
        }
        assert!(accepted.is_empty(), "accepted {accepted:?}");
        let valid=text.replace(columns, "{3,0,00000000-0000-0000-0000-000000000000,0},0,1,{3,0,11111111-1111-1111-1111-111111111111,0},1,0,0")
               .replace("{{0,0}}",r#"{{0,1,6,{"N",1000}}}"#);
        validate_sheet(&deflate(valid.as_bytes()).unwrap()).unwrap();
        let named = text.replace(
            "{{0,0}}",
            r#"{{0,4,0,{"S","A4"},14,{"S","name, ""quoted"""},16,{"N",80.5},19,{"N",4}}}"#,
        );
        validate_sheet(&deflate(named.as_bytes()).unwrap()).unwrap();
        for (from, to) in [
            (r#"{0},{0},{0},{0},"""#, r#"{0},{0},{0},{1},"""#),
            ("{0},0,0,0,1,0,0,0}", "{1},0,0,0,1,0,0,0}"),
            ("MOXCEL", "FOXCEL"),
            ("\u{feff}", ""),
            ("{8,1,12,", "{8,1,9,"),
            ("0,1,\"en\"", "0,2,\"en\""),
            ("1,0,0,0}", "1,0,0,1}"),
            ("0}", "0}junk"),
        ] {
            let broken = text.replace(from, to);
            assert_ne!(broken, text);
            assert!(
                validate_sheet(&deflate(broken.as_bytes()).unwrap()).is_err(),
                "{to}"
            );
        }
    }
}
