use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use serde_json::Value;

pub const INTERFACE: [&str; 5] = ["xml", "xml-2.20", "interface", "en", "ro"];
pub const MODEL: [&str; 5] = ["edt", "edt-2025.2.3-xml-2.20", "model", "ru", "en"];
const BOUND: [&str; 5] = ["edt", "edt-2025.2.3-xml-2.20", "interface", "en", "ro"];

pub fn prepare(root: &Path, settings: &Path) {
    let source = root.join("source");
    let module = source.join("CommonModules/Portable/Ext/Module.bsl");
    fs::create_dir_all(module.parent().unwrap()).unwrap();
    fs::write(
        source.join("Configuration.xml"),
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>PortableConfig</Name></Properties><ChildObjects><Language>Romanian</Language></ChildObjects></Configuration></MetaDataObject>"#,
    ).unwrap();
    set_designer_language_code(root, "ro");
    fs::write(source.join("CommonModules/Portable.xml"), r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20" xmlns:v8="http://v8.1c.ru/8.1/data/core"><CommonModule><Properties><Name>Portable</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Caption</v8:content></v8:item></Synonym></Properties></CommonModule></MetaDataObject>"#).unwrap();
    fs::write(&module, "Function Caption()\n    First = NStr(\"en='Order %1'\");\n    Second = NStr(\"en='Ambiguous'\");\n    Return NStr(\"en='Missing'\");\nEndFunction\n").unwrap();
    let dictionary = root.join("dictionary/src/CommonModules/Portable/Module_ro.lstr");
    fs::create_dir_all(dictionary.parent().unwrap()).unwrap();
    fs::write(
        dictionary.with_file_name("Portable_ro.lstr"),
        "Synonym=First\nSynonym=Second\n",
    )
    .unwrap();
    fs::write(&dictionary, "Method.Caption.NStr.Order\\ %1.Lines=Comanda %1\nMethod.Caption.NStr.Ambiguous.Lines=First\nMethod.Caption.NStr.Ambiguous.Lines=Second\n").unwrap();
    profile(root, settings, INTERFACE);
}

pub fn set_designer_language_code(root: &Path, code: &str) {
    let languages = root.join("source/Languages");
    fs::create_dir_all(&languages).unwrap();
    fs::write(languages.join("Romanian.xml"), format!(r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Language uuid="10000000-0000-4000-8000-000000000005"><Properties><Name>Romanian</Name><LanguageCode>{code}</LanguageCode></Properties></Language></MetaDataObject>"#)).unwrap();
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

pub fn prepare_bound(root: &Path, settings: &Path) {
    let source_config = root.join("source/src/Configuration");
    let base_config = root.join("base/src/Configuration");
    let source_controls = root.join("source/DT-INF");
    let base_controls = root.join("base/DT-INF");
    let module = root.join("source/src/CommonModules/Portable");
    let local_dictionary = root.join("dictionary/src/CommonModules/Portable");
    let base_dictionary = root.join("dictionary-base/src/CommonModules/Portable");
    for directory in [
        &source_config,
        &base_config,
        &source_controls,
        &base_controls,
        &module,
        &local_dictionary,
        &base_dictionary,
        &root.join("dictionary-base/DT-INF"),
    ] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(
        root.join("base/.project"),
        "<projectDescription><name>PortableBase</name></projectDescription>",
    )
    .unwrap();
    set_bound_source_extension(root, true);
    fs::write(
        base_controls.join("PROJECT.PMF"),
        "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\n",
    )
    .unwrap();
    fs::write(base_config.join("Configuration.mdo"), r#"<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000002"><name>PortableBase</name><languages><name>Romanian</name><languageCode>ro</languageCode></languages></mdclass:Configuration>"#).unwrap();
    fs::write(module.join("Module.bsl"), "Function Caption()\n    First = NStr(\"en='Local'\");\n    Return NStr(\"en='Inherited'\");\nEndFunction\n").unwrap();
    fs::write(
        local_dictionary.join("Module_ro.lstr"),
        "\u{feff}\r# Dictionary preamble\r#Translations for: interface\rMethod.Caption.Var.First.NStr.Local.Lines=Local override\r",
    )
    .unwrap();
    fs::write(
        root.join("dictionary/src/Romanian.tlx"),
        r#"<v8lang:V8TranslateLanguage xmlns:v8lang="http://1c.ru/langtool/v8/dt/lang/model"><languageCode>r&#111;</languageCode></v8lang:V8TranslateLanguage>"#,
    )
    .unwrap();
    fs::write(base_dictionary.join("Module_ro.lstr"), "Method.Caption.Var.First.NStr.Local.Lines=Base override\nMethod.Caption.NStr.Inherited.Lines=Base fallback\n").unwrap();
    fs::write(
        root.join("dictionary-base/DT-INF/DEPENDENT.PMF"),
        "Parent-Project: BaseOwner\n",
    )
    .unwrap();
    profile(root, settings, BOUND);
    let current = fs::read_to_string(settings).unwrap().replace(
        "dictionary-projects = [\"dictionary\"]",
        "dictionary-projects = [\"dictionary\", \"dictionary-base\"]",
    );
    fs::write(
        settings,
        format!(
            "{current}base-root = \"base\"\nbase-owner = \"BaseOwner\"\nowner = \"LocalOwner\"\n"
        ),
    )
    .unwrap();
}

pub fn set_bound_source_extension(root: &Path, extension: bool) {
    let (purpose, binding) = if extension {
        (
            "<objectBelonging>Adopted</objectBelonging><configurationExtensionPurpose>Customization</configurationExtensionPurpose>",
            "Base-Project: PortableBase\n",
        )
    } else {
        ("", "")
    };
    fs::write(
        root.join("source/DT-INF/PROJECT.PMF"),
        format!("Manifest-Version: 1.0\nRuntime-Version: 8.3.27\n{binding}"),
    )
    .unwrap();
    fs::write(root.join("source/src/Configuration/Configuration.mdo"), format!(r#"<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000001"><name>PortableExtension</name>{purpose}</mdclass:Configuration>"#)).unwrap();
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
    let parts = if mode == "interface" {
        "interface-parts = { ro = [\"nstr\"] }\n"
    } else {
        ""
    };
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
scopes = ['CommonModules\Portable']
{parts}
"#
        ),
    )
    .unwrap();
}

pub fn expected_bound(root: &Path) -> Value {
    let inventory = cli_inventory(bound_cli_output(root));
    assert_eq!(
        inventory["interface_parts"]["ro"],
        serde_json::json!(["nstr"])
    );
    let entries = inventory["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for (source, translated) in [("Local", "Local override"), ("Inherited", "Base fallback")] {
        assert!(
            entries
                .iter()
                .any(|entry| entry["source"] == source && entry["value"] == translated),
            "{entries:?}"
        );
    }
    inventory
}

pub fn bound_cli_output(root: &Path) -> Output {
    cli_output(root, BOUND, true)
}

fn cli_output(
    root: &Path,
    [format, profile, mode, source, target]: [&str; 5],
    bound: bool,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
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
        .arg(root.join("dictionary"));
    if mode == "interface" {
        command.args(["--interface-parts", "ro=nstr"]);
    }
    if bound {
        command
            .arg("--dictionary-project")
            .arg(root.join("dictionary-base"))
            .arg("--base")
            .arg(root.join("base"))
            .args(["--owner", "LocalOwner", "--base-owner", "BaseOwner"]);
    }
    command
        .args(["--scope", "CommonModules/Portable", "--dry-run", "--json"])
        .env("PATH", "")
        .output()
        .unwrap()
}

fn cli_inventory(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    result["inventory"].clone()
}

pub fn expected(root: &Path, case: [&str; 5]) -> Value {
    let inventory = cli_inventory(cli_output(root, case, false));
    let entries = inventory["entries"].as_array().unwrap();
    let mode = case[2];
    if mode == "interface" {
        assert_eq!(
            inventory["interface_parts"]["ro"],
            serde_json::json!(["nstr"])
        );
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
    inventory
}
