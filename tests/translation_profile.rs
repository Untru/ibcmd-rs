//! Exercise named translation profiles across the public CLI, source formats and CF archives.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use ibcmd_xml::{XmlElement, XmlNode, XmlReader};
use serde_json::{Value, json};

const PLATFORM: &str = "8.5.1.1529";
const FIXTURE: &str = "tests/fixtures/native-export-commands/rename/full";
const PORTABLE_UUID: &str = "6d1c2a0e-1cd0-4f00-9a00-000000000001";
const OLD_RO_CAPTION: &str = "Etichetă veche";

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

    fn descriptor(self, name: &str) -> String {
        match self {
            Self::Xml => format!("CommonModules/{name}.xml"),
            Self::Edt => format!("src/CommonModules/{name}/{name}.mdo"),
        }
    }

    fn module(self, name: &str) -> String {
        match self {
            Self::Xml => format!("CommonModules/{name}/Ext/Module.bsl"),
            Self::Edt => format!("src/CommonModules/{name}/Module.bsl"),
        }
    }
}

fn cli() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command.env("PATH", "").env_remove("JAVA_HOME");
    command
}

fn checked(command: &mut Command, success: bool) -> Output {
    let output = command.output().unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{command:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    output
}

fn report(command: &mut Command, success: bool) -> Value {
    serde_json::from_slice(&checked(command, success).stdout).unwrap()
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn fixture(relative: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(FIXTURE)
            .join(relative),
    )
    .unwrap()
}

fn make_xml(root: &Path) {
    let configuration = fixture("Configuration.xml")
        .replace("<ScriptVariant>English", "<ScriptVariant>Russian")
        .replace("<DefaultLanguage>Language.English", "<DefaultLanguage>Language.Russian")
        .replace(
            "<CommonModule>RenamedLabModule</CommonModule>",
            "<CommonModule>Consumer</CommonModule>\n\t\t\t<CommonModule>Portable</CommonModule>",
        )
        .replace(
            "<Language>English</Language>",
            "<Language>English</Language>\n\t\t\t<Language>Romanian</Language>\n\t\t\t<Language>Russian</Language>",
        );
    write(root, "Configuration.xml", &configuration);
    let english = fixture("Languages/English.xml");
    write(root, "Languages/English.xml", &english);
    for (offset, name, code) in [(3, "Romanian", "ro"), (4, "Russian", "ru")] {
        let language = english
            .replace("English", name)
            .replace(
                "<LanguageCode>en</LanguageCode>",
                &format!("<LanguageCode>{code}</LanguageCode>"),
            )
            .replace(
                "9a236262-c0b7-41e5-a4f6-48c9778f198e",
                &format!("10000000-0000-4000-8000-00000000000{offset}"),
            );
        write(root, &format!("Languages/{name}.xml"), &language);
    }

    let descriptor = fixture("CommonModules/RenamedLabModule.xml")
        .replace("RenamedLabModule", "Portable")
        .replace("<v8:lang>ru</v8:lang>", "<v8:lang>en</v8:lang>")
        .replace("Файловая база проверка", "Order caption");
    write(
        root,
        &Format::Xml.descriptor("Portable"),
        &descriptor.replace(
            "</Synonym>",
            &format!("<v8:item><v8:lang>ro</v8:lang><v8:content>{OLD_RO_CAPTION}</v8:content></v8:item></Synonym>"),
        ),
    );
    write(
        root,
        &Format::Xml.module("Portable"),
        concat!(
            "Функция Заголовок() Экспорт\n",
            "    Возврат StrTemplate(НСтр(\"en='Order %1'\"), \"123\");\n",
            "КонецФункции\n",
        ),
    );
    write(
        root,
        &Format::Xml.descriptor("Consumer"),
        &descriptor
            .replace("Portable", "Consumer")
            .replace("Order caption", "Outside caption")
            .replace(PORTABLE_UUID, "6d1c2a0e-1cd0-4f00-9a00-000000000002"),
    );
    write(
        root,
        &Format::Xml.module("Consumer"),
        concat!(
            "Функция ReadCaption() Экспорт\n",
            "    Label = НСтр(\"en='Outside'\");\n",
            "    Возврат Portable.Заголовок();\n",
            "КонецФункции\n",
        ),
    );
}

fn make_dictionaries(scratch: &Path) {
    let context = "dict/src/CommonModules/Portable";
    for (suffix, body) in [
        ("Portable_ru.lstr", "Synonym=Заказ\n"),
        (
            "Portable_ro.lstr",
            "Synonym=Comandă nouă\nSynonym=Altă comandă\n",
        ),
        (
            "Module_ru.lstr",
            "Method.Заголовок.NStr.Order\\ %1.Lines=Заказ %1\n",
        ),
        (
            "Module_ro.lstr",
            "Method.Заголовок.NStr.Order\\ %1.Lines=Comandă %1\n",
        ),
        (
            "Portable_en.trans",
            "#Translations for: model\n\nName=OrderApi\n",
        ),
        (
            "Module_en.trans",
            "#Translations for: model\n\nMethod.Заголовок.Name=OrderCaption\n",
        ),
    ] {
        write(scratch, &format!("{context}/{suffix}"), body);
    }
}

fn profiles(scratch: &Path) -> PathBuf {
    let mut contents = String::new();
    for format in [Format::Xml, Format::Edt] {
        let name = format.name();
        let profile = format.profile();
        contents.push_str(&format!(
            r#"
[[translation]]
id = "locale-{name}"
source-root = "{name}"
source-format = "{name}"
source-profile = "{profile}"
source-language = "en"
target-languages = ["ru", "ro"]
dictionary-projects = ["dict"]
scopes = ["CommonModules/Portable"]
interface-parts = {{ ru = ["captions", "nstr"], ro = ["nstr"] }}

[[translation]]
id = "model-{name}"
mode = "model"
source-root = "localized-{name}"
source-format = "{name}"
source-profile = "{profile}"
source-language = "ru"
target-languages = ["en"]
dictionary-projects = ["dict"]
"#
        ));
    }
    write(scratch, "ibcmd-rs.toml", &contents);
    scratch.join("ibcmd-rs.toml")
}

fn named(config: &Path, id: &str) -> Command {
    let mut command = cli();
    command.env("IBCMD_RS_CONFIG", config).args([
        "translate",
        "--translation-profile",
        id,
        "--json",
    ]);
    command
}

fn convert_to_edt(xml: &Path, edt: &Path) {
    checked(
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

fn export_cf(cf: &Path, xml: &Path) {
    checked(
        cli()
            .args(["cf", "export"])
            .arg(cf)
            .arg(xml)
            .args(["--platform", PLATFORM]),
        true,
    );
}

fn elements(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(child) => Some(child),
        _ => None,
    })
}

fn child<'a>(element: &'a XmlElement, name: &str) -> &'a XmlElement {
    elements(element)
        .find(|child| child.name().local() == name)
        .unwrap_or_else(|| panic!("missing {name} under {}", element.name().local()))
}

fn text(element: &XmlElement) -> String {
    element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Text(value) => Some(value.value()),
            _ => None,
        })
        .collect()
}

fn labels(path: &Path, format: Format) -> BTreeMap<String, String> {
    let document = XmlReader::from_slice(&fs::read(path).unwrap()).unwrap();
    match format {
        Format::Xml => {
            let properties = child(child(document.root(), "CommonModule"), "Properties");
            elements(child(properties, "Synonym"))
                .map(|item| (text(child(item, "lang")), text(child(item, "content"))))
                .collect()
        }
        Format::Edt => elements(document.root())
            .filter(|item| item.name().local() == "synonym")
            .map(|item| (text(child(item, "key")), text(child(item, "value"))))
            .collect(),
    }
}

fn check_localized(root: &Path, format: Format, module_name: &str) {
    assert_eq!(
        labels(&root.join(format.descriptor(module_name)), format),
        BTreeMap::from([
            ("en".to_owned(), "Order caption".to_owned()),
            ("ru".to_owned(), "Заказ".to_owned()),
            ("ro".to_owned(), OLD_RO_CAPTION.to_owned()),
        ]),
    );
    let module = fs::read_to_string(root.join(format.module(module_name))).unwrap();
    for value in ["en = 'Order %1'", "ru = 'Заказ %1'", "ro = 'Comandă %1'"] {
        assert!(module.contains(value), "{module}");
    }
    assert!(module.contains(r#", "123");"#), "{module}");
}

#[test]
fn named_profiles_select_parts_on_edt_and_designer_and_keep_them_in_cf() {
    let scratch = crate::common::temp_dir("translation-profile-paired");
    let xml = scratch.join("xml");
    let edt = scratch.join("edt");
    make_xml(&xml);
    convert_to_edt(&xml, &edt);
    make_dictionaries(&scratch);
    let config = profiles(&scratch);
    let original_dictionaries = crate::common::files(&scratch.join("dict"));

    for (source, format) in [(&xml, Format::Xml), (&edt, Format::Edt)] {
        let name = format.name();
        let profile = format!("locale-{name}");
        let original = crate::common::files(source);
        let selected = report(
            named(&config, &profile).args(["--strict", "--dry-run"]),
            true,
        );
        let inventory = &selected["inventory"];
        assert_eq!(
            inventory["interface_parts"],
            json!({"ru": ["captions", "nstr"], "ro": ["nstr"]})
        );
        let entries = inventory["entries"].as_array().unwrap();
        let mut translated: Vec<_> = entries
            .iter()
            .map(|entry| {
                assert_eq!(entry["status"], "translated", "{entry}");
                (
                    entry["target_language"].as_str().unwrap(),
                    entry["value"].as_str().unwrap(),
                )
            })
            .collect();
        translated.sort_unstable();
        assert_eq!(
            translated,
            [("ro", "Comandă %1"), ("ru", "Заказ"), ("ru", "Заказ %1")]
        );

        let nstr_only = scratch.join(format!("nstr-only-{name}"));
        let one = report(
            named(&config, &profile)
                .args(["--target-language", "ro", "--strict", "--output"])
                .arg(&nstr_only),
            true,
        );
        assert_eq!(one["inventory"]["interface_parts"], json!({"ro": ["nstr"]}));
        assert_eq!(one["inventory"]["entries"].as_array().unwrap().len(), 1);
        for object in ["Portable", "Consumer"] {
            let descriptor = format.descriptor(object);
            assert_eq!(
                fs::read(nstr_only.join(&descriptor)).unwrap(),
                original[&descriptor]
            );
        }

        let localized = scratch.join(format!("localized-{name}"));
        let applied = report(
            named(&config, &profile)
                .args(["--strict", "--output"])
                .arg(&localized),
            true,
        );
        assert_eq!(applied["inventory"], *inventory);
        check_localized(&localized, format, "Portable");
        for path in [format.module("Consumer"), format.descriptor("Consumer")] {
            assert_eq!(fs::read(localized.join(&path)).unwrap(), original[&path]);
        }

        let archive = scratch.join(format!("interface-{name}.cf"));
        let exported = scratch.join(format!("interface-{name}-export"));
        report(
            named(&config, &profile)
                .args(["--strict", "--platform", PLATFORM, "--build"])
                .arg(&archive),
            true,
        );
        export_cf(&archive, &exported);
        check_localized(&exported, Format::Xml, "Portable");

        let model_profile = format!("model-{name}");
        let model_archive = scratch.join(format!("model-{name}.cf"));
        let model_export = scratch.join(format!("model-{name}-export"));
        let model = report(
            named(&config, &model_profile)
                .args(["--platform", PLATFORM, "--build"])
                .arg(&model_archive),
            true,
        );
        assert_eq!(model["mode"], "model");
        export_cf(&model_archive, &model_export);
        check_localized(&model_export, Format::Xml, "OrderApi");
        assert!(
            !model_export
                .join(Format::Xml.descriptor("Portable"))
                .exists()
        );
        let module = fs::read_to_string(model_export.join(Format::Xml.module("OrderApi"))).unwrap();
        assert!(
            module.contains("Function OrderCaption() Export"),
            "{module}"
        );
        assert!(module.contains("StrTemplate(NStr("), "{module}");
        let caller = fs::read_to_string(model_export.join(Format::Xml.module("Consumer"))).unwrap();
        assert!(
            caller.contains("Return OrderApi.OrderCaption();"),
            "{caller}"
        );
        assert!(caller.contains("NStr(\"en='Outside'\")"), "{caller}");
        assert_eq!(crate::common::files(source), original);
    }
    assert_eq!(
        crate::common::files(&scratch.join("dict")),
        original_dictionaries
    );
}

#[test]
fn nstr_only_write_ignores_unselected_caption_addresses() {
    let scratch = crate::common::temp_dir("translation-profile-nstr-only");
    let source = scratch.join("xml");
    make_xml(&source);
    make_dictionaries(&scratch);
    let config = profiles(&scratch);
    let inactive = "CommonModules/Outside .xml";
    write(&source, inactive, "<Unselected/>");

    let preview = report(
        named(&config, "locale-xml").args(["--target-language", "ro", "--strict", "--dry-run"]),
        true,
    );
    let output = scratch.join("translated");
    let applied = report(
        named(&config, "locale-xml")
            .args(["--target-language", "ro", "--strict", "--output"])
            .arg(&output),
        true,
    );
    assert_eq!(applied["inventory"], preview["inventory"]);
    assert_eq!(fs::read(output.join(inactive)).unwrap(), b"<Unselected/>");
    assert!(
        fs::read_to_string(output.join(Format::Xml.module("Portable")))
            .unwrap()
            .contains("Comandă %1")
    );
}

#[test]
fn inline_selection_matches_profile_and_legacy_selection_reports_caption_conflict() {
    let scratch = crate::common::temp_dir("translation-profile-inline");
    let source = scratch.join("xml");
    make_xml(&source);
    make_dictionaries(&scratch);
    let config = profiles(&scratch);
    let saved = report(
        named(&config, "locale-xml").args(["--target-language", "ro", "--strict", "--dry-run"]),
        true,
    );
    let inline = |with_parts| {
        let mut command = cli();
        command
            .arg("translate")
            .arg(&source)
            .args([
                "--source-format",
                "xml",
                "--source-profile",
                Format::Xml.profile(),
                "--mode",
                "interface",
                "--source-language",
                "en",
                "--target-language",
                "ro",
                "--scope",
                "CommonModules/Portable",
                "--dictionary-project",
            ])
            .arg(scratch.join("dict"))
            .args(["--strict", "--json"]);
        if with_parts {
            command.args(["--interface-parts", "ro=nstr"]);
        }
        command
    };
    let selected = report(inline(true).arg("--dry-run"), true);
    assert_eq!(saved["inventory"], selected["inventory"]);

    let output = scratch.join("rejected");
    let legacy = report(inline(false).arg("--output").arg(&output), false);
    assert!(
        legacy["inventory"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| { entry["target_language"] == "ro" && entry["status"] == "conflict" })
    );
    assert!(!output.exists());

    let invalid = report(
        named(&config, "locale-xml")
            .args(["--target-language", "de", "--output"])
            .arg(&output),
        false,
    );
    assert!(!invalid["errors"].as_array().unwrap().is_empty());
    assert!(!output.exists());
}
