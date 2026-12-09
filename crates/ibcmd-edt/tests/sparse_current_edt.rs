//! Current-EDT (2026.2) sparse-writer tolerance: fields that the newer writer
//! omits when they hold their default value are read with the witnessed default
//! while older writers keep their dense output. Unknown input still fails closed.

use ibcmd_edt::{ConversionOptions, Project, ReaderLimits, read_xml_source, xml_to_edt};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use std::path::PathBuf;

fn options() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2026.2.2".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

fn base_tree() -> SourceTree {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/empty-xml-8.3.27");
    let source = read_xml_source(dir, ReaderLimits::default()).unwrap();
    let kept: Vec<SourceEntry> = source
        .entries()
        .iter()
        .filter(|entry| {
            entry.path().as_str() != "ConfigDumpInfo.xml"
                && !entry.path().as_str().starts_with(".ibcmd-provenance/")
        })
        .cloned()
        .collect();
    SourceTree::new(kept).unwrap()
}

fn project(entries: &[(&str, &str)]) -> Project {
    let conversion = xml_to_edt(&base_tree(), &options()).unwrap();
    let mut all: Vec<SourceEntry> = conversion
        .tree
        .entries()
        .iter()
        .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
        .cloned()
        .collect();
    for (path, body) in entries {
        all.push(
            SourceEntry::from_bytes(SourcePath::new(*path).unwrap(), body.as_bytes().to_vec())
                .unwrap(),
        );
    }
    Project::from_tree(SourceTree::new(all).unwrap()).unwrap()
}

const SPARSE_CATALOG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000010">
  <name>Sparse</name>
  <attributes uuid="10000000-0000-4000-8000-000000000011">
    <name>Code</name>
    <type>
      <types>String</types>
    </type>
  </attributes>
</mdclass:Catalog>
"#;

#[test]
fn sparse_current_edt_catalog_reads_with_witnessed_defaults() {
    let project = project(&[("src/Catalogs/Sparse/Sparse.mdo", SPARSE_CATALOG)]);
    let conversion = ibcmd_edt::edt_to_xml(&project, &options()).unwrap();
    let catalog = conversion
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "Catalogs/Sparse.xml")
        .expect("sparse catalog XML");
    let text = std::str::from_utf8(catalog.bytes()).unwrap();
    assert!(text.contains("<LevelCount>2</LevelCount>"), "{text}");
    assert!(text.contains("MinValue"), "{text}");
}

#[test]
fn unknown_current_edt_property_still_fails_closed() {
    let broken = SPARSE_CATALOG.replace(
        "</mdclass:Catalog>",
        "  <unknownCurrentProperty>1</unknownCurrentProperty>\n</mdclass:Catalog>",
    );
    let project = project(&[("src/Catalogs/Sparse/Sparse.mdo", &broken)]);
    assert!(ibcmd_edt::edt_to_xml(&project, &options()).is_err());
}
