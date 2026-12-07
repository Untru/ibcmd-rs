//! Compact descriptor-only #888 cohort from the pinned public fixtures.
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct StaticOwner {
    pub kind: &'static str,
    pub name: String,
    pub uuid: String,
}

/// Both cohorts use the same simple Document.CovTemplate reference; only
/// these static root objects change. No bodies or additional files are used.
pub fn append(
    source: &Path,
    coverage: &Path,
    modern: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) -> Vec<StaticOwner> {
    let platform = if modern { "8.5.1.1529" } else { "8.3.27.2214" };
    let native = coverage.join(platform).join("combined/native");
    let mut collections = vec![
        ("DocumentNumerators", "DocumentNumerator"),
        ("FunctionalOptionsParameters", "FunctionalOptionsParameter"),
        ("Interfaces", "Interface"),
        ("StyleItems", "StyleItem"),
    ];
    if modern {
        collections.push(("PaletteColors", "PaletteColor"));
    }
    let mut added = Vec::new();
    let mut root_children = String::new();
    for (folder, kind) in collections {
        let mut paths = std::fs::read_dir(native.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
            .collect::<Vec<_>>();
        paths.sort();
        for path in paths {
            let mut data = std::fs::read(&path).unwrap();
            if kind == "FunctionalOptionsParameter" {
                let xml = String::from_utf8(data).unwrap();
                assert!(xml.contains("Document.CovRecorder"));
                data = xml
                    .replace("Document.CovRecorder", "Document.CovTemplate")
                    .into_bytes();
            }
            let model = MetadataXml::parse(&data).unwrap();
            let object = model.object().unwrap();
            assert_eq!(object.name, kind);
            let name = object
                .child("Properties")
                .unwrap()
                .child_text("Name")
                .unwrap();
            assert_eq!(path.file_stem().unwrap().to_str().unwrap(), name);
            root_children.push_str(&format!("<{kind}>{name}</{kind}>"));
            added.push(StaticOwner {
                kind,
                name: name.into(),
                uuid: object.attr("uuid").unwrap().to_owned(),
            });
            files.push((
                source.join(folder).join(path.file_name().unwrap()),
                Arc::new(data),
            ));
        }
    }
    let original = String::from_utf8(std::mem::take(configuration)).unwrap();
    *configuration = original
        .replace("</ChildObjects>", &(root_children + "</ChildObjects>"))
        .into_bytes();
    assert_eq!(added.len(), if modern { 17 } else { 14 });
    added
}

/// Expected record and class order comes from the root's stored collection
/// traversal, not from the registry writer's own intermediate result.
pub fn assert_registry(
    root_tree: &ibcmd_restructure::brace::Brace,
    text: &[u8],
    owners: &[StaticOwner],
) {
    use ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts;
    use ibcmd_restructure_engine::restructure::caches::root::{collections, kind_of_class};
    let facts = configuration_service_facts(root_tree).unwrap();
    let registry = ibcmd_restructure_engine::si::parse(text).unwrap();
    let class_by_kind = collections(root_tree)
        .into_iter()
        .map(|collection| (kind_of_class(&collection.class).unwrap(), collection.class))
        .collect::<std::collections::BTreeMap<_, _>>();
    let expected = std::iter::once(facts.uuid.clone())
        .chain(
            facts
                .children
                .iter()
                .flat_map(|(_, objects)| objects.iter().cloned()),
        )
        .collect::<Vec<_>>();
    assert_eq!(
        registry
            .records
            .iter()
            .map(|record| record.uuid.clone())
            .collect::<Vec<_>>(),
        expected,
        "root first-use registry traversal"
    );
    let expected_classes = facts
        .children
        .iter()
        .filter(|(_, objects)| !objects.is_empty())
        .map(|(kind, _)| class_by_kind[kind.as_str()].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        registry.classes[1..],
        expected_classes,
        "native first-use class order"
    );
    for owner in owners {
        let record = registry
            .records
            .iter()
            .find(|record| record.uuid == owner.uuid)
            .unwrap();
        assert_eq!(&record.parent, &facts.uuid);
        assert_eq!(&record.name, &owner.name);
        assert_eq!(registry.classes[record.kind], class_by_kind[owner.kind]);
        assert!(
            text[record.start..record.end].ends_with(b",0,0"),
            "{} flags",
            owner.name
        );
    }
}
