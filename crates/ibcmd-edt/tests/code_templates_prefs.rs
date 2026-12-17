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
        // One storage per key. The store escapes everything outside
        // printable ASCII, and a space, `:`, `#`, `!` and `=` of a key.
        with_control(
            &clean,
            PATH,
            concat!(
                r#"base={"templates"\:[]}"#,
                "\n",
                r#"base.\u041A\u043E\u0434={"templates"\:[{"name"\:"a\=b"}]}"#,
                "\n",
                r#"\uD83D\uDE00\ a\:b\#c\!d\=e\\f={"templates"\:[{"name"\:"\uD83D\uDE00"}]}"#,
                "\n",
                // Gson's HTML-safe form of `=` inside a JSON string.
                r#"html={"templates"\:[{"name"\:"a\\u003db"}]}"#,
                "\n",
                "eclipse.preferences.version=1\n",
            ),
        ),
        // Admitted without a witnessed EDT file: no storage was saved.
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
        format!("{PREFS}{}\n", r#"project={"templates"\:[]}"#),
        format!("{PREFS}{}\n", r#"other={"templates"\:[],"extra"\:1}"#),
        format!("{PREFS}{}\n", r#"other={"templates"\:{}}"#),
        format!("{PREFS}{}\n", r#"other={"templates"\:[1]}"#),
        format!("{PREFS}other={{}}\n"),
        format!("{PREFS}other=[]\n"),
        format!("{PREFS}other=not-json\n"),
        format!("{PREFS}{}\n", r#"other={"templates"\:[]}\"#),
        format!("{PREFS}{}\n", r#"other={"templates"\:[]}\u00"#),
        format!("{PREFS}{}\n", r#"other={"templates"\:[]}\u00zz"#),
        format!("{PREFS}{}\n", r#"other\uD800={"templates"\:[]}"#),
        format!("{PREFS}{}\n", r#"a b={"templates"\:[]}"#),
        format!("{PREFS}{}\n", r#"a:b={"templates"\:[]}"#),
        format!("{PREFS}{}\n", r#"#x={"templates"\:[]}"#),
        format!("{PREFS}{}\n", r#"!x={"templates"\:[]}"#),
        format!("{PREFS}{}\n", r#" x={"templates"\:[]}"#),
        format!("{PREFS}{}\n", r#"project ={"templates"\:[]}"#),
        format!("{PREFS}{}\n", "Код={\"templates\"\\:[]}"),
        format!("{PREFS}{}\n", "other={\"templates\"\\:[\r]}"),
        format!("{PREFS}{}\n", "other={\"templates\"\\:[]}\\\u{416}"),
        format!("{PREFS}not-a-property\n"),
        format!("{PREFS}{}\n", r#"={"templates"\:[]}"#),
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
            let message = error.to_string();
            assert!(
                message.contains(PATH) && message.contains("unsupported code template preferences"),
                "{contents:?}: {message}"
            );
        }
        assert!(!xml.exists());
    }
}
