use ibcmd_edt::{
    ConversionOptions, Project, ReaderLimits, edt_to_xml, read_directory_source, read_xml_source,
    xml_to_edt,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree, publish_new_with_limits};

const PATH: &str = ".settings/ManagedEnvironments.prefs";
const PREFS: &str = "\
CLIENT=true
EXTERNAL_CONN=false
MNG_CLIENT=true
MOBILE_AUTONOMOUS_SERVER=false
MOBILE_CLIENT=false
MOBILE_SERVER=false
MOBILE_THIN_CLIENT=false
SERVER=true
THIN_CLIENT=true
WEB_CLIENT=true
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
fn managed_environments_are_accounted_without_changing_xml() {
    let clean = project();
    let baseline = edt_to_xml(&Project::from_tree(clean.clone()).unwrap(), &options()).unwrap();
    let changed = PREFS
        .replacen("CLIENT=true", "CLIENT=false", 1)
        .replace('\n', "\r\n");
    for input in [
        clean.clone(),
        with_control(&clean, PATH, PREFS),
        with_control(&clean, PATH, &changed),
        with_control(
            &clean,
            PATH,
            "eclipse.preferences.version=1\nSERVER=false\n",
        ),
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
fn unknown_or_invalid_controls_refuse_before_publication() {
    let clean = project();
    for (path, contents) in [
        (PATH, format!("{PREFS}unknown=true\n")),
        (PATH, format!("{PREFS}CLIENT=false\n")),
        (PATH, PREFS.replace("MNG_CLIENT=true", "MNG_CLIENT=maybe")),
        (PATH, PREFS.replace("version=1", "version=2")),
        (PATH, "CLIENT=true\n".to_owned()),
        (PATH, format!("{PREFS}not-a-property\n")),
        (PATH, String::new()),
        (".settings/unknown.prefs", PREFS.to_owned()),
    ] {
        let root = tempfile::tempdir().unwrap();
        let edt = root.path().join("edt");
        let xml = root.path().join("xml");
        let mut input = with_control(&clean, path, &contents);
        if path != PATH {
            input = with_control(&input, PATH, PREFS);
        }
        publish_new_with_limits(&input, &edt, ReaderLimits::default()).unwrap();
        let memory = edt_to_xml(&Project::from_tree(input).unwrap(), &options()).unwrap_err();
        let disk = read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&options())
            .and_then(|conversion| conversion.publish_new(&xml))
            .unwrap_err();
        for error in [memory, disk] {
            assert!(error.to_string().contains(path), "{error}");
        }
        assert!(!xml.exists());
    }
}
