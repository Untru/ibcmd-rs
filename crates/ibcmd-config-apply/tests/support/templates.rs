//! Clean-room CommonTemplate and Catalog-owned Template descriptors using the
//! public generated fixture scaffold. No native application data is retained.

use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure::names::deflate;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

pub(crate) struct TemplateStage {
    pub(crate) packed: BTreeMap<String, Vec<u8>>,
    pub(crate) common: String,
    pub(crate) owned: String,
    pub(crate) catalog: String,
    pub(crate) changed: Vec<u8>,
}

pub(crate) fn template_stage(profile: BootstrapProfile) -> TemplateStage {
    template_stage_variant(profile, "TextDocument", None)
}

pub(crate) fn template_stage_variant(
    profile: BootstrapProfile,
    template_type: &str,
    replace_catalog: Option<&str>,
) -> TemplateStage {
    template_stage_membership(profile, template_type, replace_catalog, true, true, true)
}

pub(crate) fn template_stage_membership(
    profile: BootstrapProfile,
    template_type: &str,
    replace_catalog: Option<&str>,
    common_member: bool,
    common_body: bool,
    owned_template: bool,
) -> TemplateStage {
    assert!(!common_body || common_member);
    let (runtime, dialect, empty) = match profile {
        BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
        BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
    };
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let scaffold = repo.join("file-infobase").join(empty);
    let public = repo.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
    let anchor = PathBuf::from("existing-template-activation");
    let common_xml =
        fs::read_to_string(public.join("CommonTemplates/CovTemplateType_TextDocument.xml"))
            .unwrap()
            .replace(
                "<TemplateType>TextDocument</TemplateType>",
                &format!("<TemplateType>{template_type}</TemplateType>"),
            );
    let owned_xml = format!(
        "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"{dialect}\"><Template uuid=\"6fb2622e-dcba-4996-87e5-54f859e5ff9d\"><Properties><Name>OwnedText</Name><Synonym/><Comment/><TemplateType>{template_type}</TemplateType></Properties></Template></MetaDataObject>"
    );
    let common_owner =
        ibcmd_metadata_blob::parse_simple_metadata_xml_properties(common_xml.as_bytes())
            .unwrap()
            .uuid;
    let member = if common_member {
        "<CommonTemplate>CovTemplateType_TextDocument</CommonTemplate>"
    } else {
        ""
    };
    let configuration = fs::read_to_string(scaffold.join("Configuration.xml"))
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<Catalog>CovTemplate</Catalog>{member}</ChildObjects>"),
        );
    let mut catalog_xml = fs::read_to_string(public.join("Catalogs/CovTemplate.xml")).unwrap();
    if owned_template {
        catalog_xml = catalog_xml.replace(
            "<ChildObjects/>",
            "<ChildObjects><Template>OwnedText</Template></ChildObjects>",
        );
    }
    if let Some(uuid) = replace_catalog {
        let marker = "<Catalog uuid=\"";
        let start = catalog_xml.find(marker).unwrap() + marker.len();
        let end = start + catalog_xml[start..].find('"').unwrap();
        catalog_xml.replace_range(start..end, uuid);
    }
    let mut files = vec![
        (
            anchor.join("Configuration.xml"),
            Arc::new(configuration.as_bytes().to_vec()),
        ),
        (
            anchor.join("Languages/Русский.xml"),
            Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
        ),
        (
            anchor.join("Catalogs/CovTemplate.xml"),
            Arc::new(catalog_xml.into_bytes()),
        ),
    ];
    if common_member {
        files.push((
            anchor.join("CommonTemplates/CovTemplateType_TextDocument.xml"),
            Arc::new(common_xml.into_bytes()),
        ));
    }
    if owned_template {
        files.push((
            anchor.join("Catalogs/CovTemplate/Templates/OwnedText.xml"),
            Arc::new(owned_xml.as_bytes().to_vec()),
        ));
    }
    let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
    let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
    let id = |name: &str| compiler.index.uuid_of(name).unwrap().to_owned();
    let common = format!("{common_owner}.0");
    let owned = format!(
        "{}.0",
        ibcmd_metadata_blob::parse_simple_metadata_xml_properties(owned_xml.as_bytes())
            .unwrap()
            .uuid
    );
    let catalog = id("Catalog.CovTemplate");
    let mut packed = BTreeMap::from([
        ("root".to_owned(), deflate(&root::root_row(&facts)).unwrap()),
        (
            "version".to_owned(),
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ]);
    for entry in compiler.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        packed.insert(
            entry.uuid.clone(),
            deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                .unwrap(),
        );
    }
    for name in [
        common_body.then_some(&common),
        owned_template.then_some(&owned),
    ]
    .into_iter()
    .flatten()
    {
        packed.insert(
            name.clone(),
            deflate(b"\xef\xbb\xbfsmall native TextDocument").unwrap(),
        );
    }
    let mut text = Vec::from(b"\xef\xbb\xbf".as_slice());
    text.resize(2_430_003, b'A');
    let changed =
        ibcmd_compiler_families::compiler::families::template_payload::encode_text_source(
            &text,
            &mut || Ok(()),
        )
        .unwrap();
    let names = packed.keys().cloned().collect::<Vec<_>>();
    packed.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || {
            uuid::Uuid::new_v4().to_string()
        }))
        .unwrap(),
    );
    TemplateStage {
        packed,
        common,
        owned,
        catalog,
        changed,
    }
}
