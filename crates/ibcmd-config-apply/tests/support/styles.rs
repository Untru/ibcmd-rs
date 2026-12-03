//! Generated Style/StyleItem cohort matching the public native control
//! declarations, with two clean-room values in the measured body grammar.
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure::names::deflate;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

pub(crate) struct StyleStage {
    pub(crate) packed: BTreeMap<String, Vec<u8>>,
    pub(crate) body: String,
    pub(crate) item: String,
    pub(crate) changed: Vec<u8>,
}

pub(crate) fn style_stage(profile: BootstrapProfile) -> StyleStage {
    let (runtime, dialect, empty) = match profile {
        BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
        BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
    };
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let scaffold = repo.join("file-infobase").join(empty);
    let public = repo.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
    let anchor = PathBuf::from("existing-style-activation");
    let configuration=fs::read_to_string(scaffold.join("Configuration.xml")).unwrap().replace("</ChildObjects>","<Style>CovTemplate</Style><Style>CovErpParityStyle</Style><StyleItem>CovStyleColorTomato</StyleItem></ChildObjects>");
    let mut files = vec![
        (
            anchor.join("Configuration.xml"),
            Arc::new(configuration.as_bytes().to_vec()),
        ),
        (
            anchor.join("Languages/Русский.xml"),
            Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
        ),
    ];
    for path in [
        "Styles/CovTemplate.xml",
        "Styles/CovErpParityStyle.xml",
        "StyleItems/CovStyleColorTomato.xml",
    ] {
        files.push((
            anchor.join(path),
            Arc::new(fs::read(public.join(path)).unwrap()),
        ));
    }
    let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
    let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
    let body = format!(
        "{}.0",
        compiler.index.uuid_of("Style.CovErpParityStyle").unwrap()
    );
    let item = compiler
        .index
        .uuid_of("StyleItem.CovStyleColorTomato")
        .unwrap()
        .to_owned();
    let mut packed = BTreeMap::from([
        ("root".into(), deflate(&root::root_row(&facts)).unwrap()),
        (
            "version".into(),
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
    let plain = if profile == BootstrapProfile::Platform83 {
        format!("{{1,2,{{{{-1}},0,{{3,0,{{123}}}}}},{{{{0,{item}}},0,{{3,0,{{5649426}}}}}}}}")
    } else {
        format!(
            "{{2,2,{{{{-1}},0,{{4,0,{{123}},0}}}},{{{{0,{item}}},0,{{4,0,{{5649426}},0}}}},{{0}}}}"
        )
    };
    let changed = deflate(plain.replace("{123}", "{456}").as_bytes()).unwrap();
    packed.insert(body.clone(), deflate(plain.as_bytes()).unwrap());
    let names = packed.keys().cloned().collect::<Vec<_>>();
    packed.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || {
            uuid::Uuid::new_v4().to_string()
        }))
        .unwrap(),
    );
    StyleStage {
        packed,
        body,
        item,
        changed,
    }
}
