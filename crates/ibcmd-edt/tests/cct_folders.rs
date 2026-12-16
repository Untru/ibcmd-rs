use ibcmd_edt::{
    ConversionOptions, ReaderLimits, edt_to_xml, read_directory_project, read_project, xml_to_edt,
};
use ibcmd_xml::source_tree::SourceTree;
use std::{fs, path::Path};

const CHART: &str = "src/ChartsOfCharacteristicTypes/CovTemplate/CovTemplate.mdo";
const VALUE: &str =
    "<type><types>String</types><stringQualifiers><length>10</length></stringQualifiers></type>";

fn setup(folder: &str, value: &str) -> tempfile::TempDir {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/1c-fixtures/tools/coverage/trial_inputs/reports/ChartOfCharacteristicTypes");
    let temp = tempfile::tempdir().unwrap();
    for path in [
        ".project",
        "DT-INF/PROJECT.PMF",
        "src/Configuration/Configuration.mdo",
        CHART,
    ] {
        let target = temp.path().join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(source.join(path), target).unwrap();
    }
    let chart = temp.path().join(CHART);
    let data = fs::read_to_string(&chart).unwrap();
    let nodes = format!(
        r#"<predefined>
        <items id="11111111-2222-4333-8444-555555555555"><name>Root</name><isFolder>true</isFolder><code>001</code><type/>
          <content id="22222222-2222-4333-8444-555555555555"><name>Group</name><isFolder>true</isFolder><code>002</code>{folder}
            <content id="33333333-2222-4333-8444-555555555555"><name>Value</name><code>003</code>{value}</content>
          </content>
        </items>
    </predefined>"#
    );
    fs::write(
        chart,
        data.replace("</mdclass:Chart", &format!("{nodes}</mdclass:Chart")),
    )
    .unwrap();
    temp
}

fn options() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

fn descriptor(tree: &SourceTree) -> String {
    let data = tree
        .entries()
        .iter()
        .find(|e| e.path().as_str() == CHART)
        .unwrap()
        .bytes();
    std::str::from_utf8(data)
        .unwrap()
        .split_whitespace()
        .collect()
}

#[test]
fn nested_folder_without_type_matches_explicit_empty_on_both_paths() {
    let mut baseline = None;
    for folder in ["<type/>", ""] {
        let input = setup(folder, VALUE);
        let path = input.path();
        let original = fs::read_to_string(path.join(CHART)).unwrap();
        let project = read_project(path, ReaderLimits::default()).unwrap();
        let xml = edt_to_xml(&project, &options()).unwrap().tree;
        let disk = read_directory_project(path)
            .unwrap()
            .edt_to_xml(&options())
            .unwrap();
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("xml");
        disk.publish_new(&output).unwrap();
        for entry in xml.entries() {
            assert_eq!(
                fs::read(output.join(entry.path().as_str())).unwrap(),
                entry.bytes()
            );
        }
        let returned = xml_to_edt(&xml, &options()).unwrap();
        let text = descriptor(&returned.tree);
        assert!(text.contains("uuid=\"1e7e0a71-4601-5e4d-a634-615d601c5ce2\""));
        let expected = original
            .split("<predefined>")
            .nth(1)
            .unwrap()
            .split("</predefined>")
            .next()
            .unwrap()
            .split_whitespace()
            .collect::<String>()
            .replace("</code><content", "</code><type/><content");
        assert!(
            text.contains(&format!("<predefined>{expected}</predefined>")),
            "{text}"
        );
        let reread = ibcmd_edt::Project::from_tree(returned.tree).unwrap();
        let repeated = edt_to_xml(&reread, &options()).unwrap();
        assert_eq!(repeated.tree, xml);
        assert_eq!(fs::read_to_string(path.join(CHART)).unwrap(), original);
        if let Some(first) = &baseline {
            assert_eq!(first, &text);
        }
        baseline = Some(text);
    }
}

#[test]
fn missing_leaf_and_unrelated_unsupported_field_still_fail() {
    for (folder, leaf, message) in [
        ("", "", "predefined node missing <type>"),
        ("<unknown/>", VALUE, "unexpected <unknown>"),
        ("<isFolder>true</isFolder>", VALUE, "unexpected <isFolder>"),
        ("<type/><type/>", VALUE, "unexpected <type>"),
    ] {
        let input = setup(folder, leaf);
        let project = read_project(input.path(), ReaderLimits::default()).unwrap();
        let memory = edt_to_xml(&project, &options()).unwrap_err();
        let disk = read_directory_project(input.path())
            .unwrap()
            .edt_to_xml(&options())
            .unwrap_err();
        for error in [memory, disk] {
            assert!(error.to_string().contains(message), "{error}");
        }
    }
}
