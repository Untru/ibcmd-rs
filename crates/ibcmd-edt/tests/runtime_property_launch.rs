use ibcmd_edt::{
    ConversionOptions, Project, ReaderLimits, edt_to_xml, read_directory_source, read_xml_source,
    xml_to_edt,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree, publish_new_with_limits};

const PATH: &str = ".settings/RuntimePropertyLaunch.prefs";
const PREFS: &str = "ClientServer=true
eclipse.preferences.version=1
";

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
fn runtime_property_launch_is_accounted_without_changing_xml() {
    let clean = project();
    let baseline = edt_to_xml(&Project::from_tree(clean.clone()).unwrap(), &options()).unwrap();
    for input in [
        clean.clone(),
        with_control(&clean, PATH, PREFS),
        with_control(
            &clean,
            PATH,
            "ClientServer=false\r\neclipse.preferences.version=1\r\n",
        ),
        // Admitted by the reader's default for an absent key, not by a
        // witnessed EDT file.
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
fn invalid_runtime_property_launch_refuses_before_publication() {
    let clean = project();
    for contents in [
        format!("{PREFS}unknown=true\n"),
        format!("{PREFS}ClientServer=false\n"),
        PREFS.replace("ClientServer=true", "ClientServer=maybe"),
        PREFS.replace("version=1", "version=2"),
        "ClientServer=true\n".to_owned(),
        format!("{PREFS}not-a-property\n"),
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
            let message = error.to_string();
            assert!(
                message.contains(PATH) && message.contains("unsupported BSL launch preferences"),
                "{contents:?}: {message}"
            );
        }
        assert!(!xml.exists());
    }
}
