//! Exercise translation and the public archive workflow without a platform or JVM.
use ibcmd_xml::{XmlElement, XmlNode, XmlReader};
use serde_json::Value;
use std::collections::BTreeMap;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const PLATFORM: &str = "8.5.1.1529";
const PORTABLE_UUID: &str = "6d1c2a0e-1cd0-4f00-9a00-000000000001";
const MODULE_XML: &str = "CommonModules/Portable.xml";
const MODULE_BSL: &str = "CommonModules/Portable/Ext/Module.bsl";
const INTERFACE_BSL: &str = r#"Function Caption() Export
    Return StrTemplate(NStr("en='Order %1'"), "123");
EndFunction
"#;

const DESIGNER_FIXTURE: &str = "tests/fixtures/native-export-commands/rename/full";
const MODULE_CONTEXT: &str = "src/CommonModules/Portable";
const FORM_NAME: &str = "ДополнительноеОписание";
const FORM_SCOPE: &str = "CommonForms/ДополнительноеОписание/Form";
const FORM_BODY: &str = "CommonForms/ДополнительноеОписание/Ext/Form.xml";

#[derive(Clone, Copy)]
enum Format {
    Xml,
    Edt,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::Xml => "xml",
            Self::Edt => "edt",
        }
    }

    fn profile(self) -> &'static str {
        match self {
            Self::Xml => "xml-2.21",
            Self::Edt => "edt-2025.2.3-xml-2.21",
        }
    }
}

fn cli() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command.env("PATH", "").env_remove("JAVA_HOME");
    command
}

fn report(command: &mut Command, success: bool) -> Value {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().unwrap();
    assert_eq!(
        status.success(),
        success,
        "{command:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr),
    );
    let report: Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(report["ok"], success);
    report
}

fn write(root: &Path, relative: &str, body: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn fixture(relative: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(DESIGNER_FIXTURE)
            .join(relative),
    )
    .unwrap()
}

fn source_tree(root: &Path, mode: &str) {
    let mut config = fixture("Configuration.xml")
        .replace("RenamedLabModule", "Portable")
        .replace("<Language>English</Language>", "<Language>English</Language>\n\t\t\t<Language>Romanian</Language>\n\t\t\t<Language>Russian</Language>");
    let language = fixture("Languages/English.xml");
    write(root, "Languages/English.xml", &language);
    for (offset, name, code) in [(3, "Romanian", "ro"), (4, "Russian", "ru")] {
        let xml = language
            .replace("English", name)
            .replace(
                "<LanguageCode>en</LanguageCode>",
                &format!("<LanguageCode>{code}</LanguageCode>"),
            )
            .replace(
                "9a236262-c0b7-41e5-a4f6-48c9778f198e",
                &format!("10000000-0000-4000-8000-00000000000{offset}"),
            );
        write(root, &format!("Languages/{name}.xml"), &xml);
    }
    let module = fixture("CommonModules/RenamedLabModule.xml")
        .replace("RenamedLabModule", "Portable")
        .replace("<v8:lang>ru</v8:lang>", "<v8:lang>en</v8:lang>")
        .replace("Файловая база проверка", "Order label");
    if mode == "model" {
        config = config.replace("<ScriptVariant>English", "<ScriptVariant>Russian")
            .replace("<DefaultLanguage>Language.English", "<DefaultLanguage>Language.Russian")
            .replace("<CommonModule>Portable</CommonModule>", "<CommonModule>Consumer</CommonModule>\n\t\t\t<CommonModule>Portable</CommonModule>");
        write(
            root,
            "CommonModules/Consumer.xml",
            &module
                .replace("Portable", "Consumer")
                .replace(PORTABLE_UUID, "6d1c2a0e-1cd0-4f00-9a00-000000000002"),
        );
        write(
            root,
            "CommonModules/Consumer/Ext/Module.bsl",
            "Функция ReadCaption() Экспорт\n    Возврат Portable.Заголовок();\nКонецФункции\n",
        );
    }
    write(root, "Configuration.xml", &config);
    write(root, MODULE_XML, &module);
    write(
        root,
        MODULE_BSL,
        if mode == "model" {
            "Функция Заголовок() Экспорт\n    Возврат \"Order\";\nКонецФункции\n"
        } else {
            INTERFACE_BSL
        },
    );
}

fn add_interface_form(root: &Path) {
    let metadata = include_str!(
        "fixtures/file-infobase/default-button-source/CommonForms/ДополнительноеОписание.xml"
    )
    .replace("version=\"2.20\"", "version=\"2.21\"")
    .replace(
        " xmlns:style=",
        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" xmlns:style=",
    )
    .replace("<v8:lang>ru</v8:lang>", "<v8:lang>en</v8:lang>")
    .replace(
        "Дополнительное описание</v8:content>",
        "Additional details</v8:content>",
    );
    let body = include_str!(
        "fixtures/file-infobase/default-button-source/CommonForms/ДополнительноеОписание/Ext/Form.xml"
    )
    .replace("version=\"2.20\"", "version=\"2.21\"")
    .replace(
        " xmlns:style=",
        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" xmlns:style=",
    )
    .replace("<v8:lang>ru</v8:lang>", "<v8:lang>en</v8:lang>")
    .replace("Поле HTMLДокумента</v8:content>", "HTML document</v8:content>")
    .replace(
        "<AutoTitle>false</AutoTitle>",
        "<Title><v8:item><v8:lang>en</v8:lang><v8:content>Order card</v8:content></v8:item></Title>\n\t<AutoTitle>false</AutoTitle>",
    );
    let module = include_str!(
        "fixtures/file-infobase/default-button-source/CommonForms/ДополнительноеОписание/Ext/Form/Module.bsl"
    );
    let config = fs::read_to_string(root.join("Configuration.xml"))
        .unwrap()
        .replace(
            "<CommonModule>Portable</CommonModule>",
            "<CommonModule>Portable</CommonModule>\n\t\t\t<CommonForm>ДополнительноеОписание</CommonForm>",
        );
    write(root, "Configuration.xml", &config);
    write(root, &format!("CommonForms/{FORM_NAME}.xml"), &metadata);
    write(root, FORM_BODY, &body);
    write(
        root,
        &format!("CommonForms/{FORM_NAME}/Ext/Form/Module.bsl"),
        module,
    );
}

fn edt_pair(xml: &Path, edt: &Path) {
    report(
        cli().arg("convert").arg(xml).arg(edt).args([
            "--source-format",
            "xml",
            "--source-profile",
            Format::Xml.profile(),
            "--target-format",
            "edt",
            "--target-profile",
            Format::Edt.profile(),
        ]),
        true,
    );
}

fn translate(input: &Path, dictionary: &Path, format: Format, mode: &str) -> Command {
    let mut command = cli();
    command
        .arg("translate")
        .arg(input)
        .args([
            "--source-format",
            format.name(),
            "--source-profile",
            format.profile(),
            "--mode",
            mode,
        ])
        .arg("--dictionary-project")
        .arg(dictionary)
        .arg("--json");
    if mode == "interface" {
        command.args([
            "--source-language",
            "en",
            "--target-language",
            "ro",
            "--scope",
            "CommonModules/Portable",
        ]);
    } else {
        command.args(["--source-language", "ru", "--target-language", "en"]);
    }
    command
}

fn export_archive(input: &Path, export: &Path) {
    let exported = report(
        cli()
            .args(["cf", "export"])
            .arg(input)
            .arg(export)
            .args(["--platform", PLATFORM]),
        true,
    );
    let storage = &exported["export"]["storage"];
    assert_eq!(storage["failed"], 0);
    let mut opaque = storage["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["disposition"] == "opaque")
        .map(|entry| entry["logical_name"].as_str().unwrap())
        .collect::<Vec<_>>();
    opaque.sort_unstable();
    assert_eq!(opaque, ["root", "version", "versions"]);
}

fn child<'a>(element: &'a XmlElement, name: &str) -> &'a XmlElement {
    element
        .children()
        .iter()
        .find_map(|node| match node {
            XmlNode::Element(child) if child.name().local() == name => Some(child),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {name} under {}", element.name().local()))
}

fn localized_label(xml: &Path) -> BTreeMap<String, String> {
    let document = XmlReader::from_slice(&fs::read(xml).unwrap()).unwrap();
    let properties = child(child(document.root(), "CommonModule"), "Properties");
    localized_items(child(properties, "Synonym"))
}

fn localized_items(field: &XmlElement) -> BTreeMap<String, String> {
    let text = |item: &XmlElement, field| {
        child(item, field)
            .children()
            .iter()
            .find_map(|node| match node {
                XmlNode::Text(text) => Some(text.value().to_owned()),
                _ => None,
            })
            .unwrap()
    };
    field
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Element(item) => Some((text(item, "lang"), text(item, "content"))),
            _ => None,
        })
        .collect()
}

fn put_interface_dictionary(root: &Path, code: &str, caption: &str, synonym: &str) {
    write(
        root,
        &format!("{MODULE_CONTEXT}/Module_{code}.lstr"),
        &format!("Method.Caption.NStr.Order\\ %1.Lines={caption}\n"),
    );
    write(
        root,
        &format!("{MODULE_CONTEXT}/Portable_{code}.lstr"),
        &format!("Synonym={synonym}\n"),
    );
}

#[test]
fn interface_archive_keeps_en_and_both_dictionary_languages_on_either_source() {
    let scratch = crate::common::temp_dir("translation-acceptance-interface");
    let xml = scratch.join("xml");
    let edt = scratch.join("edt");
    let dictionaries = scratch.join("dictionaries");
    source_tree(&xml, "interface");
    add_interface_form(&xml);
    edt_pair(&xml, &edt);
    put_interface_dictionary(&dictionaries, "ro", "Comandă %1", "Comandă");
    put_interface_dictionary(&dictionaries, "ru", "Заказ %1", "Заказ");
    for (language, title, item) in [
        ("ro", "Fișă de comandă", "Document HTML"),
        ("ru", "Карточка заказа", "Документ HTML"),
    ] {
        write(
            &dictionaries,
            &format!("src/CommonForms/{FORM_NAME}/Form_{language}.lstr"),
            &format!(
                "Title={title}\nItem.ПолеHTMLДокумента.Title={item}\nAttribute.ПолеHTMLДокумента.Title={item}\n"
            ),
        );
    }

    let mut labels = Vec::new();
    for (input, format) in [(&xml, Format::Xml), (&edt, Format::Edt)] {
        let archive = scratch.join(format!("translated-{}.cf", format.name()));
        let back = scratch.join(format!("reexported-{}", format.name()));
        let result = report(
            translate(input, &dictionaries, format, "interface")
                .args([
                    "--target-language",
                    "ru",
                    "--scope",
                    FORM_SCOPE,
                    "--strict",
                    "--platform",
                    PLATFORM,
                    "--build",
                ])
                .arg(&archive),
            true,
        );
        let entries = result["inventory"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 10, "{entries:?}");
        assert!(entries.iter().all(|item| item["status"] == "translated"));
        export_archive(&archive, &back);
        labels.push(localized_label(&back.join(MODULE_XML)));
        let form = XmlReader::from_slice(&fs::read(back.join(FORM_BODY)).unwrap()).unwrap();
        assert_eq!(
            localized_items(child(form.root(), "Title")),
            BTreeMap::from([
                ("en".into(), "Order card".into()),
                ("ro".into(), "Fișă de comandă".into()),
                ("ru".into(), "Карточка заказа".into()),
            ])
        );
        let module = fs::read_to_string(back.join(MODULE_BSL)).unwrap();
        for label in ["en = 'Order %1'", "ro = 'Comandă %1'", "ru = 'Заказ %1'"] {
            assert!(module.contains(label), "{module}");
        }
        assert!(module.contains("StrTemplate(NStr(") && module.contains(r#", "123");"#));
    }
    assert_eq!(labels[0], labels[1]);
    assert_eq!(
        labels[0],
        BTreeMap::from([
            ("en".into(), "Order label".into()),
            ("ro".into(), "Comandă".into()),
            ("ru".into(), "Заказ".into()),
        ])
    );
    assert_eq!(
        fs::read_to_string(xml.join(MODULE_BSL)).unwrap(),
        INTERFACE_BSL
    );
    assert!(
        !fs::read_to_string(edt.join("src/CommonModules/Portable/Module.bsl"))
            .unwrap()
            .contains("Comandă")
    );
}

#[test]
fn placeholder_or_missing_dictionary_rejects_archive_without_mutating_the_input() {
    let scratch = crate::common::temp_dir("translation-acceptance-refusal");
    let xml = scratch.join("xml");
    source_tree(&xml, "interface");
    let absent = scratch.join("absent");
    let invalid = scratch.join("invalid");
    put_interface_dictionary(&invalid, "ro", "Comandă %2", "Comandă");

    for (dictionary, reason) in [(&absent, None), (&invalid, Some("invalid_translation"))] {
        let archive = scratch.join("rejected.cf");
        let result = report(
            translate(&xml, dictionary, Format::Xml, "interface")
                .args(["--strict", "--platform", PLATFORM, "--build"])
                .arg(&archive),
            false,
        );
        assert!(result["published"].is_null());
        assert!(!archive.exists());
        if let Some(reason) = reason {
            assert!(
                result["inventory"]["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|entry| entry["status"] == reason)
            );
        } else {
            assert!(!result["errors"].as_array().unwrap().is_empty());
        }
        assert_eq!(
            fs::read_to_string(xml.join(MODULE_BSL)).unwrap(),
            INTERFACE_BSL
        );
    }
}

#[test]
fn model_archive_preserves_renamed_module_uuid_and_resolves_the_call_in_both_formats() {
    let scratch = crate::common::temp_dir("translation-acceptance-model");
    let xml = scratch.join("xml");
    let edt = scratch.join("edt");
    let dictionaries = scratch.join("dictionaries");
    source_tree(&xml, "model");
    edt_pair(&xml, &edt);
    write(
        &dictionaries,
        &format!("{MODULE_CONTEXT}/Portable_en.trans"),
        "#Translations for: model\n\nName=OrderApi\n",
    );
    write(
        &dictionaries,
        &format!("{MODULE_CONTEXT}/Module_en.trans"),
        "#Translations for: model\n\nMethod.Заголовок.Name=OrderCaption\n",
    );

    for (input, format) in [(&xml, Format::Xml), (&edt, Format::Edt)] {
        let archive = scratch.join(format!("model-{}.cf", format.name()));
        let back = scratch.join(format!("model-reexported-{}", format.name()));
        let result = report(
            translate(input, &dictionaries, format, "model")
                .args(["--platform", PLATFORM, "--build"])
                .arg(&archive),
            true,
        );
        let changes = result["inventory"]["entries"].as_array().unwrap();
        for renamed in ["OrderApi", "OrderCaption"] {
            assert!(changes.iter().any(|item| {
                item["value"]
                    .as_str()
                    .is_some_and(|value| value.ends_with(renamed))
            }));
        }
        export_archive(&archive, &back);
        let config = fs::read_to_string(back.join("Configuration.xml")).unwrap();
        assert!(config.contains("<ScriptVariant>English</ScriptVariant>"));
        assert!(config.contains("<DefaultLanguage>Language.English</DefaultLanguage>"));
        assert!(config.contains("<CommonModule>OrderApi</CommonModule>"));
        let renamed = fs::read_to_string(back.join("CommonModules/OrderApi.xml")).unwrap();
        assert!(renamed.contains(PORTABLE_UUID));
        assert!(!back.join(MODULE_XML).exists());
        let target =
            fs::read_to_string(back.join("CommonModules/OrderApi/Ext/Module.bsl")).unwrap();
        assert!(target.contains("Function OrderCaption() Export"));
        assert!(target.contains("Return \"Order\";"));
        let caller =
            fs::read_to_string(back.join("CommonModules/Consumer/Ext/Module.bsl")).unwrap();
        assert!(
            caller.contains("Return OrderApi.OrderCaption();"),
            "{caller}"
        );
    }
    assert!(
        fs::read_to_string(xml.join(MODULE_BSL))
            .unwrap()
            .contains("Функция Заголовок")
    );
    assert!(
        fs::read_to_string(edt.join("src/CommonModules/Portable/Module.bsl"))
            .unwrap()
            .contains("Функция Заголовок")
    );
}

#[test]
fn strict_build_reports_unhandled_html_resource_and_does_not_publish() {
    let scratch = crate::common::temp_dir("translation-acceptance-unsupported");
    let xml = scratch.join("xml");
    let dictionaries = scratch.join("dictionary");
    let archive = scratch.join("rejected.cf");
    let asset = "CommonTemplates/HelpWitness/Ext/Template.html";
    let help = "<!doctype html><title>English Help</title>";
    source_tree(&xml, "interface");
    write(&xml, asset, help);
    put_interface_dictionary(&dictionaries, "ro", "Comandă %1", "Comandă");
    let result = report(
        translate(&xml, &dictionaries, Format::Xml, "interface")
            .args([
                "--scope",
                "CommonTemplates/HelpWitness",
                "--strict",
                "--platform",
                PLATFORM,
                "--build",
            ])
            .arg(&archive),
        false,
    );
    assert!(result["published"].is_null());
    assert!(
        result["inventory"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["status"] == "unsupported" && entry["location"]["source_path"] == asset
            })
    );
    assert!(!archive.exists());
    assert_eq!(fs::read_to_string(xml.join(asset)).unwrap(), help);
}
