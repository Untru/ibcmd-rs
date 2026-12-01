use std::{fs, path::Path, process::Command};

use serde_json::Value;

pub fn prepare(root: &Path, settings: &Path) {
    let source = root.join("source");
    let module = source.join("CommonModules/Portable/Ext/Module.bsl");
    fs::create_dir_all(module.parent().unwrap()).unwrap();
    fs::write(
        source.join("Configuration.xml"),
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>PortableConfig</Name></Properties></Configuration></MetaDataObject>"#,
    ).unwrap();
    fs::write(&module, "Function Caption()\n    First = NStr(\"en='Order %1'\");\n    Second = NStr(\"en='Ambiguous'\");\n    Return NStr(\"en='Missing'\");\nEndFunction\n").unwrap();
    let dictionary = root.join("dictionary/src/CommonModules/Portable/Module_ro.lstr");
    fs::create_dir_all(dictionary.parent().unwrap()).unwrap();
    fs::write(&dictionary, "Method.Caption.NStr.Order\\ %1.Lines=Comanda %1\nMethod.Caption.NStr.Ambiguous.Lines=First\nMethod.Caption.NStr.Ambiguous.Lines=Second\n").unwrap();
    fs::create_dir_all(source.join(".settings")).unwrap();
    fs::write(
        source.join(".settings/translation_storages.yml"),
        "read: ['context:interface']\n",
    )
    .unwrap();
    let existing = fs::read_to_string(settings).unwrap();
    fs::write(
        settings,
        format!(
            r#"{existing}
[[translation]]
id = "test"
source-root = "source"
source-format = "xml"
source-profile = "xml-2.20"
source-language = "en"
target-languages = ["ro"]
dictionary-projects = ["dictionary"]
scopes = ["CommonModules/Portable"]
"#
        ),
    )
    .unwrap();
}

pub fn expected(root: &Path) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .arg("translate")
        .arg(root.join("source"))
        .args([
            "--source-format",
            "xml",
            "--source-profile",
            "xml-2.20",
            "--mode",
            "interface",
            "--source-language",
            "en",
            "--target-language",
            "ro",
            "--dictionary-project",
        ])
        .arg(root.join("dictionary"))
        .args(["--scope", "CommonModules/Portable", "--dry-run", "--json"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    let entries = result["inventory"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    for status in ["translated", "conflict", "missing"] {
        assert!(entries.iter().any(|entry| entry["status"] == status));
    }
    result["inventory"].clone()
}
