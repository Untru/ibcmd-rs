use ibcmd_edt::{
    ConversionOptions, Project, ReaderLimits, edt_to_xml, read_directory_source, read_xml_source,
    xml_to_edt,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree, publish_new_with_limits};

const PATH: &str = ".settings/com.e1c.g5.v8.dt.lcore.ui.templates.prefs";
const PREFS: &str = "eclipse.preferences.version=1\nproject={\"templates\"\\:[]}\n";

fn options() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

fn project() -> SourceTree {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/file-infobase/empty-xml-8.3.27"
    );
    let source = read_xml_source(path, ReaderLimits::default()).unwrap();
    let xml = SourceTree::new(
        source
            .entries()
            .iter()
            .filter(|entry| entry.path().as_str() != "ConfigDumpInfo.xml")
            .cloned()
            .collect(),
    )
    .unwrap();
    let generated = xml_to_edt(&xml, &options()).unwrap().tree;
    SourceTree::new(
        generated
            .entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect(),
    )
    .unwrap()
}

fn with_control(tree: &SourceTree, path: &str, contents: &str) -> SourceTree {
    let control =
        SourceEntry::from_bytes(SourcePath::new(path).unwrap(), contents.as_bytes().to_vec())
            .unwrap();
    SourceTree::new(tree.entries().iter().cloned().chain([control]).collect()).unwrap()
}

#[test]
fn code_templates_are_accounted_without_changing_xml() {
    let clean = project();
    let baseline = edt_to_xml(&Project::from_tree(clean.clone()).unwrap(), &options()).unwrap();
    for input in [
        clean.clone(),
        with_control(&clean, PATH, PREFS),
        with_control(&clean, PATH, &PREFS.replace('\n', "\r\n")),
        // One storage per key; Eclipse escapes non-Latin-1 key characters.
        with_control(
            &clean,
            PATH,
            "base={\"templates\"\\:[]}\nbase.\\u041A\\u043E\\u0434={\"templates\"\\:[{\"name\"\\:\"a\\=b\"}]}\neclipse.preferences.version=1\n",
        ),
        with_control(&clean, PATH, "eclipse.preferences.version=1\n"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let edt = root.path().join("edt");
        let xml = root.path().join("xml");
        publish_new_with_limits(&input, &edt, ReaderLimits::default()).unwrap();
        let memory = edt_to_xml(&Project::from_tree(input.clone()).unwrap(), &options()).unwrap();
        let disk = read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&options())
            .unwrap();
        let paths: Vec<_> = input.entries().iter().map(|e| e.path().as_str()).collect();
        let mut in_memory: Vec<_> = memory.accounting.iter().map(|e| e.path.as_str()).collect();
        let mut on_disk: Vec<_> = disk.accounting.iter().map(|e| e.path.as_str()).collect();
        in_memory.sort_unstable();
        on_disk.sort_unstable();
        assert_eq!(in_memory, paths);
        assert_eq!(on_disk, paths);
        assert_eq!(memory.tree, baseline.tree);
        disk.publish_new(&xml).unwrap();
        assert_eq!(
            read_xml_source(&xml, ReaderLimits::default()).unwrap(),
            baseline.tree
        );
    }
}

#[test]
fn invalid_code_templates_refuse_before_publication() {
    let clean = project();
    for contents in [
        format!("{PREFS}project={{\"templates\"\\:[]}}\n"),
        format!("{PREFS}other={{\"templates\"\\:[],\"extra\"\\:1}}\n"),
        format!("{PREFS}other={{\"templates\"\\:{{}}}}\n"),
        format!("{PREFS}other={{\"templates\"\\:[1]}}\n"),
        format!("{PREFS}other={{}}\n"),
        format!("{PREFS}other=[]\n"),
        format!("{PREFS}other=not-json\n"),
        format!("{PREFS}other={{\"templates\"\\:[]}}\\\n"),
        format!("{PREFS}other={{\"templates\"\\:[]}}\\u00\n"),
        format!("{PREFS}not-a-property\n"),
        format!("{PREFS}={{\"templates\"\\:[]}}\n"),
        PREFS.replace("version=1", "version=2"),
        "project={\"templates\"\\:[]}\n".to_owned(),
        String::new(),
    ] {
        let root = tempfile::tempdir().unwrap();
        let edt = root.path().join("edt");
        let xml = root.path().join("xml");
        let input = with_control(&clean, PATH, &contents);
        publish_new_with_limits(&input, &edt, ReaderLimits::default()).unwrap();
        let memory = edt_to_xml(&Project::from_tree(input).unwrap(), &options()).unwrap_err();
        let disk = read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&options())
            .and_then(|conversion| conversion.publish_new(&xml))
            .unwrap_err();
        for error in [memory, disk] {
            assert!(error.to_string().contains(PATH), "{contents:?}: {error}");
        }
        assert!(!xml.exists());
    }
}
