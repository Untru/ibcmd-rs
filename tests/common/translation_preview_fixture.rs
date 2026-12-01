use std::{fs, path::Path, process::Command};

use serde_json::Value;

pub const INTERFACE: [&str; 5] = ["xml", "xml-2.20", "interface", "en", "ro"];
pub const MODEL: [&str; 5] = ["edt", "edt-2025.2.3-xml-2.20", "model", "ru", "en"];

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
    profile(root, settings, INTERFACE);
}

pub fn prepare_model(root: &Path, settings: &Path) {
    let controls = root.join("source/DT-INF");
    let configuration = root.join("source/src/Configuration");
    let module = root.join("source/src/CommonModules/Portable");
    let dictionary = root.join("dictionary/src/CommonModules/Portable");
    for directory in [&controls, &configuration, &module, &dictionary] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(
        root.join("source/.project"),
        "<projectDescription><name>PortableConfig</name></projectDescription>",
    )
    .unwrap();
    fs::write(
        controls.join("PROJECT.PMF"),
        "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\n",
    )
    .unwrap();
    fs::write(configuration.join("Configuration.mdo"), r#"<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000001"><name>PortableConfig</name><scriptVariant>Russian</scriptVariant><defaultLanguage>Language.Russian</defaultLanguage><languages><name>Russian</name><languageCode>ru</languageCode></languages><languages><name>English</name><languageCode>en</languageCode></languages><commonModules>CommonModule.Portable</commonModules></mdclass:Configuration>"#).unwrap();
    fs::write(module.join("Portable.mdo"), r#"<mdclass:CommonModule xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000004"><name>Portable</name></mdclass:CommonModule>"#).unwrap();
    fs::write(module.join("Module.bsl"), "// Caption source\nФункция Заголовок() Экспорт\n    Возврат НСтр(\"ru='Заказ'; en='Order'\");\nКонецФункции\n").unwrap();
    fs::write(
        dictionary.join("Module_en.trans"),
        "Method.Заголовок.Name=Caption\n",
    )
    .unwrap();
    fs::write(dictionary.join("Portable_en.trans"), "Name=PortableModel\n").unwrap();
    profile(root, settings, MODEL);
}

fn profile(
    root: &Path,
    settings: &Path,
    [format, profile, mode, source_language, target]: [&str; 5],
) {
    let source = root.join("source");
    fs::create_dir_all(source.join(".settings")).unwrap();
    fs::write(
        source.join(".settings/translation_storages.yml"),
        "read: ['context:interface', 'context:model']\n",
    )
    .unwrap();
    let existing = fs::read_to_string(settings).unwrap();
    fs::write(
        settings,
        format!(
            r#"{existing}
[[translation]]
id = "test"
mode = "{mode}"
source-root = "source"
source-format = "{format}"
source-profile = "{profile}"
source-language = "{source_language}"
target-languages = ["{target}"]
dictionary-projects = ["dictionary"]
scopes = ["CommonModules/Portable"]
"#
        ),
    )
    .unwrap();
}

pub fn expected(root: &Path, [format, profile, mode, source, target]: [&str; 5]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .arg("translate")
        .arg(root.join("source"))
        .args([
            "--source-format",
            format,
            "--source-profile",
            profile,
            "--mode",
            mode,
            "--source-language",
            source,
            "--target-language",
            target,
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
    if mode == "interface" {
        assert_eq!(entries.len(), 3);
        for status in ["translated", "conflict", "missing"] {
            assert!(entries.iter().any(|entry| entry["status"] == status));
        }
    } else {
        for value in [
            "CommonModule.PortableModel",
            "CommonModules/Portable/Module.Method.Caption",
        ] {
            assert!(
                entries.iter().any(|entry| entry["value"] == value),
                "{entries:?}"
            );
        }
        assert!(entries.iter().any(|entry| {
            entry["value"] == "CommonModules/Portable/Module.Method.Caption"
                && entry["location"]["line"] == 2
        }));
    }
    result["inventory"].clone()
}
