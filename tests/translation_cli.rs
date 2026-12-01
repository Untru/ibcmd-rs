use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::Value;

const BSL: &str = "Function Caption() Export\n    Return NStr(\"en='Order %1'\");\nEndFunction\n";
const DICTIONARY: &str = "Method.Caption.NStr.Order\\ %1.Lines=Comandă %1\n";

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn source(root: &Path, format: &str) -> PathBuf {
    let module = if format == "xml" {
        write(
            root,
            "Configuration.xml",
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>PortableConfig</Name></Properties><ChildObjects><Language>English</Language><Language>Romanian</Language></ChildObjects></Configuration></MetaDataObject>"#,
        );
        for (name, language, id) in [
            ("English", "en", "10000000-0000-4000-8000-000000000002"),
            ("Romanian", "ro", "10000000-0000-4000-8000-000000000003"),
        ] {
            write(
                root,
                &format!("Languages/{name}.xml"),
                &format!(
                    r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Language uuid="{id}"><Properties><Name>{name}</Name><LanguageCode>{language}</LanguageCode></Properties></Language></MetaDataObject>"#
                ),
            );
        }
        "CommonModules/Portable/Ext/Module.bsl"
    } else {
        write(
            root,
            "DT-INF/PROJECT.PMF",
            "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\n",
        );
        write(
            root,
            "src/Configuration/Configuration.mdo",
            r#"<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000001"><name>PortableConfig</name><languages><name>English</name><languageCode>en</languageCode></languages><languages><name>Romanian</name><languageCode>ro</languageCode></languages></mdclass:Configuration>"#,
        );
        "src/CommonModules/Portable/Module.bsl"
    };
    write(root, module, BSL);
    PathBuf::from(module)
}

fn dictionary(root: &Path, contents: &str) {
    write(root, "src/CommonModules/Portable/Module_ro.lstr", contents);
}

fn run(input: &Path, dict: &Path, format: &str, flags: &[&str], output: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .arg("translate")
        .arg(input)
        .args([
            "--source-format",
            format,
            "--source-profile",
            if format == "xml" {
                "xml-2.20"
            } else {
                "edt-2025.2.3-xml-2.20"
            },
            "--mode",
            "interface",
            "--source-language",
            "en",
            "--target-language",
            "ro",
            "--dictionary-project",
        ])
        .arg(dict)
        .args(["--scope", "CommonModules/Portable", "--json"])
        .args(flags)
        .env("PATH", "");
    if let Some(path) = output {
        command.arg(path);
    }
    command.output().unwrap()
}

fn report(output: Output, expected_success: bool) -> Value {
    assert_eq!(
        output.status.success(),
        expected_success,
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn paired_formats_preview_then_publish_in_the_original_format_offline() {
    let scratch = crate::common::temp_dir("translation-cli-paired");
    let dict = scratch.join("dictionary");
    dictionary(&dict, DICTIONARY);
    let mut entries = Vec::new();
    for format in ["xml", "edt"] {
        let input = scratch.join(format);
        let module = source(&input, format);
        let dest = scratch.join(format!("out-{format}"));
        let preview = report(run(&input, &dict, format, &["--dry-run"], None), true);
        assert!(preview["published"].is_null());
        assert!(!dest.exists());
        let applied = report(run(&input, &dict, format, &["--output"], Some(&dest)), true);
        assert_eq!(preview["inventory"], applied["inventory"]);
        let mut entry = applied["inventory"]["entries"][0].clone();
        assert_eq!(entry["status"], "translated");
        assert_eq!(entry["value"], "Comandă %1");
        entry["location"]
            .as_object_mut()
            .unwrap()
            .remove("source_path");
        entries.push(entry);
        assert!(
            fs::read_to_string(dest.join(&module))
                .unwrap()
                .contains("ro = 'Comandă %1'")
        );
        assert_eq!(fs::read_to_string(input.join(module)).unwrap(), BSL);
    }
    assert_eq!(entries[0], entries[1]);
    assert_eq!(
        fs::read_to_string(dict.join("src/CommonModules/Portable/Module_ro.lstr")).unwrap(),
        DICTIONARY
    );
}

#[test]
fn strict_and_conflicting_plans_leave_no_partial_tree_or_archive() {
    let scratch = crate::common::temp_dir("translation-cli-refusal");
    let dict = scratch.join("dictionary");
    let input = scratch.join("xml");
    let module = source(&input, "xml");
    let output = scratch.join("translated");
    dictionary(&dict, "Irrelevant=value\n");
    let missing = report(
        run(
            &input,
            &dict,
            "xml",
            &["--strict", "--output"],
            Some(&output),
        ),
        false,
    );
    assert_eq!(missing["inventory"]["entries"][0]["status"], "missing");
    assert!(!output.exists());
    dictionary(
        &dict,
        &format!("{DICTIONARY}Method.Caption.NStr.Order\\ %1.Lines=Altă %1\n"),
    );
    let archive = scratch.join("bad.cf");
    let conflict = report(
        run(
            &input,
            &dict,
            "xml",
            &["--platform", "8.3.27.1989", "--build"],
            Some(&archive),
        ),
        false,
    );
    assert_eq!(conflict["inventory"]["entries"][0]["status"], "conflict");
    assert!(!archive.exists());
    assert_eq!(fs::read_to_string(input.join(module)).unwrap(), BSL);
    let existing = scratch.join("existing");
    write(&existing, "guard", "old output");
    report(
        run(&input, &dict, "xml", &["--output"], Some(&existing)),
        false,
    );
    assert_eq!(
        fs::read_to_string(existing.join("guard")).unwrap(),
        "old output"
    );
}

#[test]
fn rejects_the_wrong_edt_base_before_applying_inherited_translations() {
    let scratch = crate::common::temp_dir("translation-cli-wrong-base");
    let dict = scratch.join("dictionary");
    dictionary(&dict, DICTIONARY);
    let input = scratch.join("extension");
    source(&input, "edt");
    let descriptor = "src/Configuration/Configuration.mdo";
    let extension = fs::read_to_string(input.join(descriptor)).unwrap().replace(
        "</mdclass:Configuration>",
        "<configurationExtensionPurpose>Customization</configurationExtensionPurpose></mdclass:Configuration>",
    );
    write(&input, descriptor, &extension);
    write(
        &input,
        "DT-INF/PROJECT.PMF",
        "Base-Project: ExpectedBase\nManifest-Version: 1.0\nRuntime-Version: 8.3.27\n",
    );
    let base = scratch.join("base");
    source(&base, "edt");
    write(
        &base,
        ".project",
        "<projectDescription><name>AnotherBase</name></projectDescription>",
    );
    let destination = scratch.join("translated");
    let result = report(
        run(
            &input,
            &dict,
            "edt",
            &["--base", base.to_str().unwrap(), "--output"],
            Some(&destination),
        ),
        false,
    );
    assert!(
        result["errors"][0]
            .as_str()
            .unwrap()
            .contains("does not match EDT Base-Project")
    );
    assert!(!destination.exists());
}
