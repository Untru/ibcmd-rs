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

fn mark_extension(root: &Path, format: &str) {
    let (path, end, controls) = if format == "xml" {
        (
            "Configuration.xml",
            "</Properties>",
            "<ObjectBelonging>Adopted</ObjectBelonging><ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>",
        )
    } else {
        (
            "src/Configuration/Configuration.mdo",
            "</mdclass:Configuration>",
            "<objectBelonging>Adopted</objectBelonging><configurationExtensionPurpose>Customization</configurationExtensionPurpose>",
        )
    };
    let config = fs::read_to_string(root.join(path)).unwrap();
    write(
        root,
        path,
        &config.replacen(end, &format!("{controls}{end}"), 1),
    );
}

fn dictionary(root: &Path, contents: &str) {
    write(root, "src/CommonModules/Portable/Module_ro.lstr", contents);
}

fn run(input: &Path, dict: &Path, format: &str, flags: &[&str], output: Option<&Path>) -> Output {
    let mut command = interface_command(input, dict, format);
    command
        .args(["--scope", "CommonModules/Portable"])
        .args(flags);
    if let Some(path) = output {
        command.arg(path);
    }
    command.output().unwrap()
}

fn interface_command(input: &Path, dict: &Path, format: &str) -> Command {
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
        .arg("--json")
        .env("PATH", "");
    command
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
fn edt_translate_registers_languages_declared_by_language_tool() {
    let scratch = crate::common::temp_dir("translation-cli-tlx-languages");
    let input = scratch.join("input");
    let dict = scratch.join("dictionary");
    let output = scratch.join("translated");
    let module = source(&input, "edt");
    let descriptor = "src/Configuration/Configuration.mdo";
    let source_config = fs::read_to_string(input.join(descriptor)).unwrap().replace(
        "<languages><name>Romanian</name><languageCode>ro</languageCode></languages>",
        "",
    );
    write(&input, descriptor, &source_config);
    mark_extension(&input, "edt");
    let pristine = fs::read(input.join(descriptor)).unwrap();
    dictionary(&dict, DICTIONARY);
    write(
        &dict,
        "DT-INF/DEPENDENT.PMF",
        "Manifest-Version: 1.0\nParent-Project: PortableConfig\n",
    );
    write(
        &dict,
        "src/Languages/Romanian/Romanian.tlx",
        include_str!("fixtures/translation-tlx/Romanian.tlx"),
    );
    write(
        &dict,
        "src/CommonModules/Portable/Module_ru.lstr",
        "Method.Caption.NStr.Order\\ %1.Lines=Заказ %1\n",
    );
    write(
        &input,
        "src/Languages/Russian/Russian.tlx",
        include_str!("fixtures/translation-tlx/Russian.tlx"),
    );

    let command = || {
        let mut command = interface_command(&input, &dict, "edt");
        command.args(["--target-language", "ru"]);
        command
    };
    let preview = report(command().arg("--dry-run").output().unwrap(), true);
    let applied = report(
        command().arg("--output").arg(&output).output().unwrap(),
        true,
    );
    assert_eq!(preview["inventory"], applied["inventory"]);
    let config = fs::read_to_string(output.join(descriptor)).unwrap();
    assert!(config.contains("<languageCode>en</languageCode>"));
    assert!(config.contains("<languageCode>ro</languageCode>"));
    assert!(config.contains("<languageCode>ru</languageCode>"));
    assert!(config.contains("uuid=\"238ea41d-d2c3-4962-bd18-6dc680b0d1ae\" extendedConfigurationObject=\"593169d5-101b-423a-965b-b4c745dea4be\""));
    assert!(config.contains("uuid=\"a8a9d2af-90f6-43fb-bf03-94f5b821cf1c\" extendedConfigurationObject=\"0663bf5b-bcba-4a40-a862-a0b3baa2d884\""));
    assert!(!config.contains("INTERFACE_ONLY"));
    let translated = fs::read_to_string(output.join(&module)).unwrap();
    assert!(translated.contains("ro = 'Comandă %1'"));
    assert!(translated.contains("ru = 'Заказ %1'"));
    assert_eq!(fs::read(input.join(descriptor)).unwrap(), pristine);
    assert_eq!(fs::read_to_string(input.join(module)).unwrap(), BSL);
}

#[test]
fn edt_tlx_languages_are_in_the_built_cfe() {
    let scratch = crate::common::temp_dir("translation-cli-tlx-cfe");
    let input = scratch.join("input");
    let dict = scratch.join("dictionary");
    let base = scratch.join("base");
    let archive = scratch.join("translated.cfe");
    let exported = scratch.join("exported");
    let descriptor = "src/Configuration/Configuration.mdo";
    let original = include_str!("fixtures/translation-tlx/Configuration.mdo");
    write(&input, descriptor, original);
    source(&base, "edt");
    write(
        &base,
        ".project",
        "<projectDescription><name>TranslationBase</name></projectDescription>",
    );
    write(
        &input,
        "DT-INF/PROJECT.PMF",
        "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\nBase-Project: TranslationBase\n",
    );
    write(
        &dict,
        "DT-INF/DEPENDENT.PMF",
        "Manifest-Version: 1.0\nParent-Project: PortableConfig\n",
    );
    write(
        &dict,
        "src/Languages/Romanian/Romanian.tlx",
        include_str!("fixtures/translation-tlx/Romanian.tlx"),
    );
    write(
        &input,
        "src/Languages/Russian/Russian.tlx",
        include_str!("fixtures/translation-tlx/Russian.tlx"),
    );
    let built = interface_command(&input, &dict, "edt")
        .arg("--base")
        .arg(&base)
        .args([
            "--target-language",
            "ru",
            "--platform",
            "8.3.27.2214",
            "--build",
        ])
        .arg(&archive)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    let exported_result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(&archive)
        .arg(&exported)
        .args(["--platform", "8.3.27.2214", "--fail-on-opaque"])
        .output()
        .unwrap();
    assert!(
        exported_result.status.success(),
        "{}",
        String::from_utf8_lossy(&exported_result.stderr)
    );
    for (file, code, expected_uuid) in [
        ("Romanian", "ro", "593169d5-101b-423a-965b-b4c745dea4be"),
        ("Russian", "ru", "0663bf5b-bcba-4a40-a862-a0b3baa2d884"),
    ] {
        let xml = fs::read_to_string(exported.join(format!("Languages/{file}.xml"))).unwrap();
        assert!(xml.contains(&format!("<LanguageCode>{code}</LanguageCode>")));
        assert!(xml.contains(&format!(
            "<ExtendedConfigurationObject>{expected_uuid}</ExtendedConfigurationObject>"
        )));
    }
    assert_eq!(
        fs::read_to_string(input.join(descriptor)).unwrap(),
        original
    );
}

#[test]
fn edt_tlx_languages_and_adopted_register_build_without_archive_inputs() {
    let scratch = crate::common::temp_dir("translation-cli-tlx-cfe");
    let input = scratch.join("input");
    let dict = scratch.join("dictionary");
    let base = scratch.join("base");
    let archive = scratch.join("translated.cfe");
    let exported = scratch.join("exported");
    let descriptor = "src/Configuration/Configuration.mdo";
    let original = include_str!("fixtures/translation-tlx/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        "  <informationRegisters>InformationRegister.ProbeSparseHistory</informationRegisters>\n</mdclass:Configuration>",
    );
    write(&input, descriptor, &original);
    let register_path = "src/InformationRegisters/ProbeSparseHistory/ProbeSparseHistory.mdo";
    let sparse = include_str!(
        "../crates/ibcmd-edt/tests/fixtures/extension-adoption/sparse-register/ProbeSparseHistory.mdo"
    );
    write(&input, register_path, sparse);
    write(
        &base,
        descriptor,
        include_str!("fixtures/translation-tlx/BaseConfiguration.mdo"),
    );
    write(
        &base,
        register_path,
        include_str!("fixtures/translation-tlx/ProbeSparseHistoryBase.mdo"),
    );
    write(
        &base,
        "DT-INF/PROJECT.PMF",
        "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\n",
    );
    write(
        &base,
        ".project",
        concat!(
            "<projectDescription><name>TranslationBase</name><buildSpec>",
            "<buildCommand><name>org.eclipse.xtext.ui.shared.xtextBuilder</name>",
            "<arguments/></buildCommand></buildSpec><natures>",
            "<nature>com._1c.g5.v8.dt.core.V8ConfigurationNature</nature>",
            "<nature>org.eclipse.xtext.ui.shared.xtextNature</nature>",
            "</natures></projectDescription>",
        ),
    );
    write(
        &base,
        ".settings/Default.cset",
        r#"{"version":1,"settings":{}}"#,
    );
    write(
        &base,
        ".settings/com.e1c.g5.v8.dt.check.prefs",
        "eclipse.preferences.version=1\ndisableMassiveChecks=true\n",
    );
    write(
        &input,
        "DT-INF/PROJECT.PMF",
        "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\nBase-Project: TranslationBase\n",
    );
    write(
        &dict,
        "DT-INF/DEPENDENT.PMF",
        "Manifest-Version: 1.0\nParent-Project: PortableConfig\n",
    );
    write(
        &dict,
        "src/Languages/Romanian/Romanian.tlx",
        include_str!("fixtures/translation-tlx/Romanian.tlx"),
    );
    write(
        &input,
        "src/Languages/Russian/Russian.tlx",
        include_str!("fixtures/translation-tlx/Russian.tlx"),
    );
    let built = interface_command(&input, &dict, "edt")
        .arg("--base")
        .arg(&base)
        .args([
            "--target-language",
            "ru",
            "--platform",
            "8.3.27.2214",
            "--build",
        ])
        .arg(&archive)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    let exported_result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(&archive)
        .arg(&exported)
        .args(["--platform", "8.3.27.2214", "--fail-on-opaque"])
        .output()
        .unwrap();
    assert!(
        exported_result.status.success(),
        "{}",
        String::from_utf8_lossy(&exported_result.stderr)
    );
    for (file, code, expected_uuid) in [
        ("Romanian", "ro", "593169d5-101b-423a-965b-b4c745dea4be"),
        ("Russian", "ru", "0663bf5b-bcba-4a40-a862-a0b3baa2d884"),
    ] {
        let xml = fs::read_to_string(exported.join(format!("Languages/{file}.xml"))).unwrap();
        assert!(xml.contains(&format!("<LanguageCode>{code}</LanguageCode>")));
        assert!(xml.contains(&format!(
            "<ExtendedConfigurationObject>{expected_uuid}</ExtendedConfigurationObject>"
        )));
    }
    let register =
        fs::read_to_string(exported.join("InformationRegisters/ProbeSparseHistory.xml")).unwrap();
    assert_eq!(register.matches("<xr:GeneratedType ").count(), 7);
    let generated = ["<xr:TypeId>", "<xr:ValueId>"]
        .into_iter()
        .flat_map(|tag| register.split(tag).skip(1))
        .map(|tail| uuid::Uuid::parse_str(tail.split('<').next().unwrap()).unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(generated.len(), 14);
    let base_register = fs::read_to_string(base.join(register_path)).unwrap();
    assert!(
        generated
            .iter()
            .all(|id| { id.get_version_num() == 4 && !base_register.contains(&id.to_string()) })
    );
    assert_eq!(
        fs::read_to_string(input.join(register_path)).unwrap(),
        sparse
    );
    assert_eq!(
        fs::read_to_string(input.join(descriptor)).unwrap(),
        original
    );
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
        let applied = report(
            interface_command(&input, &dict, format)
                .args(["--scope", r"CommonModules\Portable", "--output"])
                .arg(&dest)
                .output()
                .unwrap(),
            true,
        );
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
                .contains("en = 'Order %1';\n\t\t\t\t|ro = 'Comandă %1'")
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
fn language_tool_placeholder_compatibility_is_explicit_and_reported() {
    let scratch = crate::common::temp_dir("translation-cli-langtool-placeholders");
    let input = scratch.join("xml");
    let module = source(&input, "xml");
    let dict = scratch.join("dictionary");
    dictionary(&dict, "Method.Caption.NStr.Order\\ %1.Lines=Comandă %2\n");
    let output = scratch.join("translated");
    let refused = report(
        run(&input, &dict, "xml", &["--output"], Some(&output)),
        false,
    );
    assert_eq!(
        refused["inventory"]["entries"][0]["status"],
        "invalid_translation"
    );
    assert!(!output.exists());

    let incompatible = run(
        &input,
        &dict,
        "xml",
        &["--language-tool-placeholders", "--strict", "--output"],
        Some(&output),
    );
    assert!(!incompatible.status.success());
    assert!(!output.exists());

    let applied = report(
        run(
            &input,
            &dict,
            "xml",
            &["--language-tool-placeholders", "--output"],
            Some(&output),
        ),
        true,
    );
    let finding = &applied["inventory"]["entries"][0];
    assert_eq!(finding["status"], "translated");
    assert!(
        finding["detail"]
            .as_str()
            .unwrap()
            .contains("changed placeholders")
    );
    assert_eq!(finding["dictionary"][0]["line"], 1);
    assert!(
        fs::read_to_string(output.join(module))
            .unwrap()
            .contains("ro = 'Comandă %2'")
    );
}

fn assert_nested_object_command_strict_refusal(format: &str) {
    let scratch = crate::common::temp_dir("translation-cli-object-command");
    let input = scratch.join("input");
    let dict = scratch.join("dictionary");
    source(&input, format);
    dictionary(&dict, DICTIONARY);
    let (path, descriptor) = if format == "xml" {
        (
            "Catalogs/Orders.xml",
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><Catalog uuid="10000000-0000-4000-8000-000000000010"><Properties><Name>Orders</Name></Properties><ChildObjects><Command uuid="10000000-0000-4000-8000-000000000011"><Properties><Name>Print</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Print order</v8:content></v8:item></Synonym></Properties></Command></ChildObjects></Catalog></MetaDataObject>"#,
        )
    } else {
        (
            "src/Catalogs/Orders/Orders.mdo",
            r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000010"><name>Orders</name><commands uuid="10000000-0000-4000-8000-000000000011"><name>Print</name><synonym><key>en</key><value>Print order</value></synonym></commands></mdclass:Catalog>"#,
        )
    };
    write(&input, path, descriptor);
    let before_input = crate::common::files(&input);
    let before_dict = crate::common::files(&dict);
    let command = || {
        let mut cmd = interface_command(&input, &dict, format);
        cmd.args(["--scope", "Catalogs/Orders/Commands/Print"]);
        cmd
    };
    let output = scratch.join("translated");
    let refused = report(
        command()
            .args(["--strict", "--output"])
            .arg(&output)
            .output()
            .unwrap(),
        false,
    );
    assert!(!output.exists());
    let preview = report(command().arg("--dry-run").output().unwrap(), true);
    let entries = preview["inventory"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["status"], "unsupported");
    assert_eq!(
        entries[0]["location"]["resource"],
        "Catalogs/Orders/Commands/Print"
    );
    assert_eq!(entries[0]["location"]["source_path"], path);
    assert_eq!(entries[0]["target_language"], "ro");
    assert!(entries[0]["location"]["key"].is_null());
    assert_eq!(refused["inventory"], preview["inventory"]);
    let artifact = scratch.join("refused.cf");
    let build_refused = report(
        command()
            .args(["--strict", "--platform", "8.3.27.1989", "--build"])
            .arg(&artifact)
            .output()
            .unwrap(),
        false,
    );
    assert_eq!(build_refused["inventory"], preview["inventory"]);
    assert!(!artifact.exists());
    assert_eq!(crate::common::files(&input), before_input);
    assert_eq!(crate::common::files(&dict), before_dict);
}

#[test]
fn nested_object_command_designer_strict_refusal() {
    assert_nested_object_command_strict_refusal("xml");
}

#[test]
fn nested_object_command_edt_strict_translation_round_trips() {
    let scratch = crate::common::temp_dir("translation-cli-object-command-edt");
    let input = scratch.join("input");
    let dict = scratch.join("dictionary");
    let output = scratch.join("translated");
    source(&input, "edt");
    dictionary(&dict, DICTIONARY);
    let path = "src/Catalogs/Orders/Orders.mdo";
    let sibling = r#"<commands uuid="10000000-0000-4000-8000-000000000012"><name>Cancel</name><synonym><key>en</key><value>Cancel order</value></synonym></commands>"#;
    write(
        &input,
        path,
        &format!(
            r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000010"><name>Orders</name><commands uuid="10000000-0000-4000-8000-000000000011"><name>Print</name><synonym><key>en</key><value>Print order</value></synonym><toolTip><key>en</key><value>Print order hint</value></toolTip></commands>{sibling}</mdclass:Catalog>"#,
        ),
    );
    let before_input = crate::common::files(&input);
    let command = |source: &Path| {
        let mut cmd = interface_command(source, &dict, "edt");
        cmd.args(["--scope", "Catalogs/Orders/Commands/Print", "--strict"]);
        cmd
    };
    let refused = report(
        command(&input)
            .arg("--output")
            .arg(&output)
            .output()
            .unwrap(),
        false,
    );
    let entries = refused["inventory"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry["status"] == "missing"));
    assert!(!output.exists());

    write(
        &dict,
        "src/Catalogs/Orders/Orders_ro.lstr",
        "Command.Print.Synonym=Tipărire comandă\nCommand.Print.ToolTip=Tipăriți comanda\nCommand.Cancel.Synonym=Anulare comandă\n",
    );
    let before_dict = crate::common::files(&dict);
    let preview = report(command(&input).arg("--dry-run").output().unwrap(), true);
    let applied = report(
        command(&input)
            .arg("--output")
            .arg(&output)
            .output()
            .unwrap(),
        true,
    );
    assert_eq!(preview["inventory"], applied["inventory"]);
    let entries = applied["inventory"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for (key, value) in [
        ("Command.Print.Synonym", "Tipărire comandă"),
        ("Command.Print.ToolTip", "Tipăriți comanda"),
    ] {
        assert!(entries.iter().any(|entry| entry["status"] == "translated"
            && entry["location"]["resource"] == "Catalogs/Orders/Orders"
            && entry["location"]["source_path"] == path
            && entry["location"]["key"] == key
            && entry["target_language"] == "ro"
            && entry["value"] == value));
    }

    let saved = fs::read_to_string(output.join(path)).unwrap();
    assert!(saved.contains(sibling));
    assert!(!saved.contains("Anulare comandă"));
    assert!(saved.contains("<value>Print order</value>"));
    assert!(saved.contains("<value>Print order hint</value>"));
    let reopened = report(command(&output).arg("--dry-run").output().unwrap(), true);
    let entries = reopened["inventory"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert!(
        entries
            .iter()
            .all(|entry| entry["status"] == "unchanged" && entry["value"] == entry["previous"])
    );
    assert_eq!(crate::common::files(&input), before_input);
    assert_eq!(crate::common::files(&dict), before_dict);
}

#[test]
fn nested_object_command_non_strict_translates_supported_resources_by_format() {
    let scratch = crate::common::temp_dir("translation-cli-object-command-nonstrict");
    let dict = scratch.join("dictionary");
    dictionary(&dict, DICTIONARY);
    write(
        &dict,
        "src/Catalogs/Orders/Orders_ro.lstr",
        "Synonym=Comenzi\nCommand.Print.Synonym=Tipărire comandă\nCommand.Print.ToolTip=Tipăriți comanda\n",
    );
    write(
        &dict,
        "src/Catalogs/Orders/Commands/Print/CommandModule_ro.lstr",
        "Method.Caption.NStr.Print\\ order.Lines=Tipărește\n",
    );
    write(
        &dict,
        "src/common_ro.lsdict",
        "#Translations for: common-interface\nPrint\\ order=Nu traduce comanda\n",
    );
    let before_dict = crate::common::files(&dict);
    for format in ["xml", "edt"] {
        let input = scratch.join(format);
        source(&input, format);
        let (path, module, command, descriptor) = if format == "xml" {
            let command = r#"<Command uuid="10000000-0000-4000-8000-000000000011"><Properties><Name>Print</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Print order</v8:content></v8:item></Synonym><ToolTip><v8:item><v8:lang>en</v8:lang><v8:content>Print order hint</v8:content></v8:item></ToolTip></Properties></Command>"#;
            (
                "Catalogs/Orders.xml",
                "Catalogs/Orders/Commands/Print/Ext/CommandModule.bsl",
                command,
                format!(
                    r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><Catalog uuid="10000000-0000-4000-8000-000000000010"><Properties><Name>Orders</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Order labels</v8:content></v8:item></Synonym></Properties><ChildObjects>{command}</ChildObjects></Catalog></MetaDataObject>"#
                ),
            )
        } else {
            let command = r#"<commands uuid="10000000-0000-4000-8000-000000000011"><name>Print</name><synonym><key>en</key><value>Print order</value></synonym><toolTip><key>en</key><value>Print order hint</value></toolTip></commands>"#;
            (
                "src/Catalogs/Orders/Orders.mdo",
                "src/Catalogs/Orders/Commands/Print/CommandModule.bsl",
                command,
                format!(
                    r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000010"><name>Orders</name><synonym><key>en</key><value>Order labels</value></synonym>{command}</mdclass:Catalog>"#
                ),
            )
        };
        write(&input, path, &descriptor);
        write(
            &input,
            module,
            "Function Caption()\n Return NStr(\"en='Print order'\");\nEndFunction\n",
        );
        let before_input = crate::common::files(&input);
        let run = || {
            let mut cmd = interface_command(&input, &dict, format);
            cmd.args(["--scope", "Catalogs/Orders"]);
            cmd
        };
        let preview = report(run().arg("--dry-run").output().unwrap(), true);
        let dest = scratch.join(format!("out-{format}"));
        let applied = report(run().arg("--output").arg(&dest).output().unwrap(), true);
        assert_eq!(preview["inventory"], applied["inventory"]);
        let entries = applied["inventory"]["entries"].as_array().unwrap();
        if format == "xml" {
            assert_eq!(entries.len(), 3, "{format}: {applied}");
            assert!(entries.iter().any(|entry| entry["status"] == "unsupported"
                && entry["location"]["resource"] == "Catalogs/Orders/Commands/Print"
                && entry["location"]["source_path"] == path
                && entry["location"]["key"].is_null()));
        } else {
            assert_eq!(entries.len(), 4, "{format}: {applied}");
            for (key, caption) in [
                ("Command.Print.Synonym", "Tipărire comandă"),
                ("Command.Print.ToolTip", "Tipăriți comanda"),
            ] {
                assert!(entries.iter().any(|entry| entry["status"] == "translated"
                    && entry["location"]["resource"] == "Catalogs/Orders/Orders"
                    && entry["location"]["source_path"] == path
                    && entry["location"]["key"] == key
                    && entry["value"] == caption));
            }
        }
        assert!(entries.iter().any(|entry| entry["status"] == "translated"
            && entry["location"]["resource"] == "Catalogs/Orders/Orders"
            && entry["value"] == "Comenzi"));
        assert!(entries.iter().any(|entry| entry["status"] == "translated"
            && entry["location"]["resource"] == "Catalogs/Orders/Commands/Print/CommandModule"
            && entry["value"] == "Tipărește"));
        let after = crate::common::files(&dest);
        assert_eq!(
            before_input.keys().collect::<Vec<_>>(),
            after.keys().collect::<Vec<_>>()
        );
        for (name, bytes) in &before_input {
            if name != path && name != module {
                assert_eq!(&after[name], bytes, "unrelated file changed: {name}");
            }
        }
        let translated_descriptor = std::str::from_utf8(&after[path]).unwrap();
        if format == "xml" {
            assert_eq!(
                translated_descriptor.matches(command).count(),
                1,
                "the complete Designer inline command must remain byte-identical"
            );
        } else {
            assert!(translated_descriptor.contains("<value>Tipărire comandă</value>"));
            assert!(translated_descriptor.contains("<value>Tipăriți comanda</value>"));
            assert!(translated_descriptor.contains("<value>Print order</value>"));
            assert!(translated_descriptor.contains("<value>Print order hint</value>"));
        }
        assert!(translated_descriptor.contains("Order labels"));
        assert!(translated_descriptor.contains("Comenzi"));
        assert!(!translated_descriptor.contains("Nu traduce comanda"));
        let translated_module = std::str::from_utf8(&after[module]).unwrap();
        assert!(translated_module.contains("en = 'Print order'"));
        assert!(translated_module.contains("ro = 'Tipărește'"));
        assert_eq!(crate::common::files(&input), before_input);
        assert_eq!(crate::common::files(&dict), before_dict);
    }
}

#[cfg(unix)]
#[test]
fn publication_resolves_parent_traversal_after_symlinks() {
    use std::os::unix::fs::symlink;

    let scratch = crate::common::temp_dir("translation-cli-resolved-destination");
    let dict = scratch.join("dictionary");
    let input = scratch.join("input");
    let outside = scratch.join("outside");
    let module = source(&input, "xml");
    dictionary(&dict, DICTIONARY);
    fs::create_dir(&outside).unwrap();
    symlink(input.join("Languages"), outside.join("link")).unwrap();
    for (flags, basename) in [
        (&["--output"][..], "translated"),
        (
            &["--platform", "8.3.27.1989", "--build"][..],
            "translated.cf",
        ),
    ] {
        let path = outside.join("link").join("..").join(basename);
        let failure = report(run(&input, &dict, "xml", flags, Some(&path)), false);
        assert!(
            failure["errors"][0]
                .as_str()
                .unwrap()
                .contains("destination must be separate")
        );
        assert!(failure["published"].is_null());
        assert!(!input.join(basename).exists());
        assert!(!outside.join(basename).exists());
    }
    assert_eq!(fs::read_to_string(input.join(&module)).unwrap(), BSL);

    fs::create_dir(outside.join("child")).unwrap();
    symlink(outside.join("child"), scratch.join("outside-link")).unwrap();
    let path = scratch.join("outside-link/../translated");
    let success = report(run(&input, &dict, "xml", &["--output"], Some(&path)), true);
    assert_eq!(success["published"], serde_json::to_value(path).unwrap());
    assert!(outside.join("translated").join(module).is_file());
}

#[test]
fn strict_interface_translation_skips_archived_designer_sources() {
    let scratch = crate::common::temp_dir("translation-cli-interface-provenance");
    let dict = scratch.join("dictionary");
    let input = scratch.join("edt");
    let module = source(&input, "edt");
    let archived = ".ibcmd-provenance/xml/CommonModules/Portable/Ext/Module.bsl";
    write(&input, archived, BSL);
    dictionary(&dict, DICTIONARY);

    let preview = report(
        interface_command(&input, &dict, "edt")
            .args(["--strict", "--dry-run"])
            .output()
            .unwrap(),
        true,
    );
    let output = scratch.join("translated");
    let applied = report(
        interface_command(&input, &dict, "edt")
            .args(["--strict", "--output"])
            .arg(&output)
            .output()
            .unwrap(),
        true,
    );
    assert_eq!(preview["inventory"], applied["inventory"]);
    let entries = applied["inventory"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["status"], "translated");
    assert!(
        fs::read_to_string(output.join(&module))
            .unwrap()
            .contains("Comandă %1")
    );
    assert!(!output.join(archived).exists());
    assert_eq!(fs::read_to_string(input.join(archived)).unwrap(), BSL);
    assert_eq!(fs::read_to_string(input.join(module)).unwrap(), BSL);
}

#[test]
fn preview_requires_the_same_registered_target_language_as_apply() {
    let scratch = crate::common::temp_dir("translation-cli-unregistered-language");
    let dict = scratch.join("dictionary");
    let input = scratch.join("xml");
    source(&input, "xml");
    dictionary(&dict, DICTIONARY);
    let config = fs::read_to_string(input.join("Configuration.xml")).unwrap();
    write(
        &input,
        "Configuration.xml",
        &config.replace("<Language>Romanian</Language>", ""),
    );
    fs::remove_file(input.join("Languages/Romanian.xml")).unwrap();

    let preview = report(
        run(&input, &dict, "xml", &["--strict", "--dry-run"], None),
        false,
    );
    let output = scratch.join("translated");
    let applied = report(
        run(
            &input,
            &dict,
            "xml",
            &["--strict", "--output"],
            Some(&output),
        ),
        false,
    );
    assert_eq!(preview["inventory"], applied["inventory"]);
    assert_eq!(preview["inventory"]["entries"][0]["status"], "translated");
    assert_eq!(preview["errors"], applied["errors"]);
    assert!(
        preview["errors"][0]
            .as_str()
            .unwrap()
            .contains("no registered Language object")
    );
    assert!(!output.exists());
}

#[test]
fn only_extension_sources_can_inherit_translations_and_languages() {
    let scratch = crate::common::temp_dir("translation-cli-extension-base");
    let dict = scratch.join("dictionary");
    dictionary(&dict, DICTIONARY);
    write(
        &dict,
        "DT-INF/DEPENDENT.PMF",
        "Manifest-Version: 1.0\nParent-Project: Base\n",
    );
    for format in ["xml", "edt"] {
        let input = scratch.join(format!("input-{format}"));
        let module = source(&input, format);
        let (descriptor, registration) = if format == "xml" {
            fs::remove_file(input.join("Languages/Romanian.xml")).unwrap();
            ("Configuration.xml", "<Language>Romanian</Language>")
        } else {
            (
                "src/Configuration/Configuration.mdo",
                "<languages><name>Romanian</name><languageCode>ro</languageCode></languages>",
            )
        };
        let config = fs::read_to_string(input.join(descriptor)).unwrap();
        write(&input, descriptor, &config.replace(registration, ""));
        let base = scratch.join(format!("base-{format}"));
        source(&base, format);
        if format == "edt" {
            write(
                &base,
                ".project",
                "<projectDescription><name>ExpectedBase</name></projectDescription>",
            );
        }
        let destination = scratch.join(format!("out-{format}"));
        let command = || {
            let mut command = interface_command(&input, &dict, format);
            command
                .args(["--owner", "Local", "--base-owner", "Base", "--base"])
                .arg(&base);
            command
        };
        for action in ["--dry-run", "--output"] {
            let mut ordinary = command();
            ordinary.arg(action);
            if action == "--output" {
                ordinary.arg(&destination);
            }
            let refused = report(ordinary.output().unwrap(), false);
            assert!(refused["inventory"].is_null());
            assert!(
                refused["errors"][0]
                    .as_str()
                    .unwrap()
                    .contains("--base requires a configuration extension source")
            );
            assert!(!destination.exists());
        }

        mark_extension(&input, format);
        let preview = report(command().arg("--dry-run").output().unwrap(), true);
        assert_eq!(preview["inventory"]["entries"][0]["value"], "Comandă %1");
        if format == "edt" {
            write(
                &input,
                "DT-INF/PROJECT.PMF",
                "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\nBase-Project: ExpectedBase\n",
            );
        }
        let applied = report(
            command()
                .arg("--output")
                .arg(&destination)
                .output()
                .unwrap(),
            true,
        );
        assert_eq!(preview["inventory"], applied["inventory"]);
        assert!(
            fs::read_to_string(destination.join(&module))
                .unwrap()
                .contains("ro = 'Comandă %1'")
        );
        assert_eq!(fs::read_to_string(input.join(module)).unwrap(), BSL);
    }
}

#[test]
fn edt_base_admission_uses_the_effective_extension_control_namespace() {
    let scratch = crate::common::temp_dir("translation-cli-edt-base-namespace");
    let input = scratch.join("input");
    let base = scratch.join("base");
    let dict = scratch.join("dictionary");
    source(&input, "edt");
    source(&base, "edt");
    dictionary(&dict, DICTIONARY);
    let descriptor = "src/Configuration/Configuration.mdo";
    let clean = fs::read_to_string(input.join(descriptor)).unwrap();
    let foreign_default = clean
        .replace(
            "<mdclass:Configuration ",
            r#"<mdclass:Configuration xmlns="urn:foreign" "#,
        )
        .replace("<name>PortableConfig", r#"<name xmlns="">PortableConfig"#)
        .replace("<languages>", r#"<languages xmlns="">"#);
    for (property, value) in [
        ("objectBelonging", "Adopted"),
        ("configurationExtensionPurpose", "Customization"),
    ] {
        for (source, namespace, allowed) in [
            (&clean, r#" xmlns="urn:foreign""#, false),
            (&foreign_default, "", false),
            (&foreign_default, r#" xmlns="""#, true),
        ] {
            let xml = source.replace(
                "</mdclass:Configuration>",
                &format!("<{property}{namespace}>{value}</{property}></mdclass:Configuration>"),
            );
            write(&input, descriptor, &xml);
            let result = report(
                interface_command(&input, &dict, "edt")
                    .arg("--base")
                    .arg(&base)
                    .arg("--dry-run")
                    .output()
                    .unwrap(),
                allowed,
            );
            if allowed {
                assert_eq!(result["inventory"]["entries"][0]["value"], "Comandă %1");
            } else {
                assert!(result["inventory"].is_null());
                assert!(
                    result["errors"][0]
                        .as_str()
                        .unwrap()
                        .contains("--base requires a configuration extension source")
                );
            }
        }
    }
}

#[test]
fn edt_project_controls_block_inconsistent_preview_and_output() {
    let scratch = crate::common::temp_dir("translation-cli-edt-project-intent");
    let input = scratch.join("input");
    let dict = scratch.join("dictionary");
    let output = scratch.join("output");
    let module = source(&input, "edt");
    dictionary(&dict, DICTIONARY);
    let module_bytes = fs::read(input.join(&module)).unwrap();
    let manifest_path = "DT-INF/PROJECT.PMF";
    let manifest = fs::read_to_string(input.join(manifest_path)).unwrap();
    let main = "<nature>com._1c.g5.v8.dt.core.V8ConfigurationNature</nature>";
    let extension = "<nature>com._1c.g5.v8.dt.core.V8ExtensionNature</nature>";

    for (bindings, natures, diagnostic) in [
        (
            "",
            extension.to_owned(),
            "V8ExtensionNature requires an extension configuration root",
        ),
        (
            "Base-Project: Base\n",
            main.to_owned(),
            "Base-Project requires an extension configuration root",
        ),
        ("Base-Project: \n", main.to_owned(), "empty Base-Project"),
        (
            "Base-Project: Base\nBase-Project: Other\n",
            main.to_owned(),
            "duplicate Base-Project",
        ),
        (
            "",
            format!("{main}{extension}"),
            "unsupported Eclipse project natures",
        ),
    ] {
        write(&input, manifest_path, &format!("{manifest}{bindings}"));
        write(
            &input,
            ".project",
            &format!(
                "<projectDescription><name>PortableConfig</name><natures>{natures}<nature>org.eclipse.xtext.ui.shared.xtextNature</nature></natures></projectDescription>"
            ),
        );
        let preview = report(
            interface_command(&input, &dict, "edt")
                .arg("--dry-run")
                .output()
                .unwrap(),
            false,
        );
        let apply = report(
            interface_command(&input, &dict, "edt")
                .arg("--output")
                .arg(&output)
                .output()
                .unwrap(),
            false,
        );
        assert_eq!(preview["errors"], apply["errors"]);
        assert!(preview["errors"][0].as_str().unwrap().contains(diagnostic));
        assert!(preview["inventory"].is_null());
        assert!(!output.exists());
    }

    write(&input, manifest_path, &manifest);
    mark_extension(&input, "edt");
    write(
        &input,
        ".project",
        &format!(
            "<projectDescription><name>PortableConfig</name><natures>{extension}<nature>org.eclipse.xtext.ui.shared.xtextNature</nature></natures></projectDescription>"
        ),
    );
    let preview = report(
        interface_command(&input, &dict, "edt")
            .arg("--dry-run")
            .output()
            .unwrap(),
        true,
    );
    let apply = report(
        interface_command(&input, &dict, "edt")
            .arg("--output")
            .arg(&output)
            .output()
            .unwrap(),
        true,
    );
    assert_eq!(preview["inventory"], apply["inventory"]);
    assert_eq!(fs::read(input.join(module)).unwrap(), module_bytes);

    write(
        &input,
        manifest_path,
        &format!("{manifest}Base-Project: ExpectedBase\n"),
    );
    let artifact = scratch.join("extension.cfe");
    let failure = report(
        interface_command(&input, &dict, "edt")
            .args(["--platform", "8.3.27.1989", "--build"])
            .arg(&artifact)
            .output()
            .unwrap(),
        false,
    );
    assert!(
        failure["errors"][0]
            .as_str()
            .unwrap()
            .contains("EDT archive build requires --base for the declared Base-Project")
    );
    assert!(!artifact.exists());
}

#[test]
fn rejects_the_wrong_edt_base_before_applying_inherited_translations() {
    let scratch = crate::common::temp_dir("translation-cli-wrong-base");
    let dict = scratch.join("dictionary");
    dictionary(&dict, DICTIONARY);
    let input = scratch.join("extension");
    source(&input, "edt");
    mark_extension(&input, "edt");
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

const MODEL_MODULE: &str =
    "Функция Заголовок() Экспорт\n    Возврат НСтр(\"ru='Заказ'; en='Order'\");\nКонецФункции\n";

fn model_source(root: &Path, format: &str) -> (PathBuf, PathBuf, PathBuf) {
    let module = source(root, format);
    write(root, module.to_str().unwrap(), MODEL_MODULE);
    if format == "xml" {
        let config = "Configuration.xml";
        let configuration = fs::read_to_string(root.join(config)).unwrap().replace(
            "</Properties>",
            "<ScriptVariant>Russian</ScriptVariant><DefaultLanguage>Language.Russian</DefaultLanguage></Properties>",
        ).replace("</ChildObjects>", "<CommonModule>Portable</CommonModule></ChildObjects>");
        write(root, config, &configuration);
        write(
            root,
            "CommonModules/Portable.xml",
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><CommonModule uuid="10000000-0000-4000-8000-000000000004"><Properties><Name>Portable</Name></Properties></CommonModule></MetaDataObject>"#,
        );
        (
            module,
            PathBuf::from("CommonModules/PortableModel/Ext/Module.bsl"),
            PathBuf::from(config),
        )
    } else {
        let config = "src/Configuration/Configuration.mdo";
        let configuration = fs::read_to_string(root.join(config)).unwrap().replace(
            "</mdclass:Configuration>",
            "<scriptVariant>Russian</scriptVariant><defaultLanguage>Language.Russian</defaultLanguage><commonModules>CommonModule.Portable</commonModules></mdclass:Configuration>",
        );
        write(root, config, &configuration);
        write(
            root,
            "src/CommonModules/Portable/Portable.mdo",
            r#"<mdclass:CommonModule xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000004"><name>Portable</name></mdclass:CommonModule>"#,
        );
        (
            module,
            PathBuf::from("src/CommonModules/PortableModel/Module.bsl"),
            PathBuf::from(config),
        )
    }
}

fn model_dictionary(root: &Path) {
    write(
        root,
        "src/CommonModules/Portable/Portable_en.trans",
        "Name=PortableModel\n",
    );
    write(
        root,
        "src/CommonModules/Portable/Module_en.trans",
        "Method.Заголовок.Name=Caption\n",
    );
}

fn model_command(input: &Path, dictionary: &Path, format: &str) -> Command {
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
            "model",
            "--source-language",
            "ru",
            "--target-language",
            "en",
            "--dictionary-project",
        ])
        .arg(dictionary)
        .arg("--json")
        .env("PATH", "");
    command
}

#[test]
fn model_preview_and_apply_rewrite_paired_metadata_and_bsl_offline() {
    let scratch = crate::common::temp_dir("translation-cli-model");
    let dictionary = scratch.join("dictionary");
    model_dictionary(&dictionary);
    for format in ["xml", "edt"] {
        let input = scratch.join(format);
        let (original_module, translated_module, config) = model_source(&input, format);
        let output = scratch.join(format!("output-{format}"));
        let archive = ".ibcmd-provenance/xml/CommonModules/Portable/Ext/Module.bsl";
        if format == "edt" {
            write(&input, archive, MODEL_MODULE);
        }
        let preview = report(
            model_command(&input, &dictionary, format)
                .args(["--scope", "CommonModules/Portable", "--dry-run"])
                .output()
                .unwrap(),
            true,
        );
        assert!(preview["published"].is_null() && !output.exists());
        let apply = report(
            model_command(&input, &dictionary, format)
                .args(["--scope", r"CommonModules\Portable", "--output"])
                .arg(&output)
                .output()
                .unwrap(),
            true,
        );
        assert_eq!(preview["inventory"], apply["inventory"]);
        let changes = apply["inventory"]["entries"].as_array().unwrap();
        assert!(
            changes
                .iter()
                .any(|entry| entry["value"] == "CommonModule.PortableModel")
        );
        assert!(changes.iter().any(|entry| {
            entry["value"] == "CommonModules/Portable/Module.Method.Caption"
                && entry["dictionary"][0]["line"] == 1
        }));
        assert!(
            fs::read_to_string(output.join(config))
                .unwrap()
                .contains("Language.English")
        );
        let bsl = fs::read_to_string(output.join(translated_module)).unwrap();
        assert!(
            bsl.contains("Function Caption() Export")
                && bsl.contains("Return NStr(\"ru='Заказ'; en='Order'\");")
        );
        assert_eq!(
            fs::read_to_string(input.join(original_module)).unwrap(),
            MODEL_MODULE
        );
        if format == "edt" {
            assert_eq!(
                fs::read_to_string(input.join(archive)).unwrap(),
                MODEL_MODULE
            );
            assert!(!output.join(archive).exists());
        }
    }
}

fn assert_model_publication_blocked(preview: Value, apply: Value, detail: &str, path: &str) {
    assert_eq!(preview["errors"], apply["errors"]);
    assert!(preview["errors"][0].as_str().unwrap().contains(detail));
    assert_eq!(preview["inventory"], apply["inventory"]);
    let blocked = preview["inventory"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["status"] == "publication_blocked")
        .collect::<Vec<_>>();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0]["location"]["source_path"], path);
    assert_eq!(blocked[0]["detail"], preview["errors"][0]);
}

#[test]
fn model_preview_and_apply_reject_changes_to_the_read_only_base() {
    let scratch = crate::common::temp_dir("translation-cli-model-base");
    let dictionary = scratch.join("dictionary");
    model_dictionary(&dictionary);
    let input = scratch.join("input");
    let base = scratch.join("base");
    model_source(&input, "xml");
    mark_extension(&input, "xml");
    let (module, _, configuration) = model_source(&base, "xml");
    let original = fs::read(base.join(&configuration)).unwrap();
    let base_module = fs::read(base.join(&module)).unwrap();
    let output = scratch.join("translated");
    let command = || {
        let mut command = model_command(&input, &dictionary, "xml");
        command
            .args(["--owner", "Extension", "--base-owner", "Base", "--base"])
            .arg(&base);
        command
    };
    let preview = report(command().arg("--dry-run").output().unwrap(), false);
    let apply = report(
        command().arg("--output").arg(&output).output().unwrap(),
        false,
    );
    assert_model_publication_blocked(
        preview,
        apply,
        "--base, which is read-only",
        module.to_str().unwrap(),
    );
    assert!(!output.exists());
    assert_eq!(fs::read(base.join(configuration)).unwrap(), original);
    assert_eq!(fs::read(base.join(module)).unwrap(), base_module);
}

#[test]
fn model_preview_and_apply_reject_transitive_changes_outside_scope() {
    let scratch = crate::common::temp_dir("translation-cli-model-scope");
    let dictionary = scratch.join("dictionary");
    model_dictionary(&dictionary);
    let input = scratch.join("input");
    let (_, _, configuration) = model_source(&input, "xml");
    write(
        &input,
        configuration.to_str().unwrap(),
        &fs::read_to_string(input.join(&configuration))
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<CommonModule>Caller</CommonModule></ChildObjects>",
            ),
    );
    write(
        &input,
        "CommonModules/Caller.xml",
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><CommonModule uuid="10000000-0000-4000-8000-000000000005"><Properties><Name>Caller</Name></Properties></CommonModule></MetaDataObject>"#,
    );
    let caller = "CommonModules/Caller/Ext/Module.bsl";
    let original = "Function ReadCaption() Export\n    Return Portable.Заголовок();\nEndFunction\n";
    write(&input, caller, original);
    let before = fs::read(input.join(caller)).unwrap();
    let output = scratch.join("translated");
    let command = || {
        let mut command = model_command(&input, &dictionary, "xml");
        command.args(["--scope", "CommonModules/Portable"]);
        command
    };
    let preview = report(command().arg("--dry-run").output().unwrap(), false);
    let apply = report(
        command().arg("--output").arg(&output).output().unwrap(),
        false,
    );
    assert_model_publication_blocked(preview, apply, "outside --scope", caller);
    assert!(!output.exists());
    assert_eq!(fs::read(input.join(caller)).unwrap(), before);
}

#[test]
fn edt_inline_base_form_captions_translate_without_prelocalized_base() {
    let scratch = crate::common::temp_dir("translation-cli-inline-base-captions");
    let base = scratch.join("base");
    let extension = scratch.join("extension");
    let ext_dict = scratch.join("ext-dict");
    let base_dict = scratch.join("base-dict");
    let output = scratch.join("translated");

    let base_form_uuid = "20000000-0000-4000-8000-000000000010";
    let ext_form_uuid = "30000000-0000-4000-8000-000000000010";

    write(
        &base,
        "DT-INF/PROJECT.PMF",
        "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\n",
    );
    write(
        &base,
        ".project",
        "<projectDescription><name>MainBase</name></projectDescription>",
    );
    write(
        &base,
        ".settings/com.e1c.langtool.v8.dt.prefs",
        "eclipse.preferences.version=1\ntranslationProperties/fillEmptyInterfaceTranslationFromSource=true\n",
    );
    write(
        &base,
        "src/Configuration/Configuration.mdo",
        r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="20000000-0000-4000-8000-000000000001">
  <name>MainBase</name>
  <languages uuid="20000000-0000-4000-8000-000000000002">
    <name>English</name>
    <synonym><key>en</key><value>English</value></synonym>
    <languageCode>en</languageCode>
  </languages>
  <commonForms>CommonForm.ProbeForm</commonForms>
</mdclass:Configuration>
"#,
    );
    write(
        &base,
        "src/CommonForms/ProbeForm/ProbeForm.mdo",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:CommonForm xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="{base_form_uuid}">
  <name>ProbeForm</name>
  <usePurposes>PersonalComputer</usePurposes>
</mdclass:CommonForm>
"#
        ),
    );
    let base_form_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<form:Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:form="http://g5.1c.ru/v8/dt/form">
  <title>
    <key>en</key>
    <value>Base Form Title</value>
  </title>
  <items xsi:type="form:Decoration">
    <name>FallbackNote</name>
    <id>1</id>
    <title>
      <key>en</key>
      <value>Untranslated Note</value>
    </title>
    <type>Label</type>
  </items>
</form:Form>
"#;
    write(&base, "src/CommonForms/ProbeForm/Form.form", base_form_xml);

    write(
        &extension,
        "DT-INF/PROJECT.PMF",
        "Manifest-Version: 1.0\nRuntime-Version: 8.3.27\nBase-Project: MainBase\n",
    );
    write(
        &extension,
        "src/Configuration/Configuration.mdo",
        r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="30000000-0000-4000-8000-000000000001">
  <name>ExtProj</name>
  <objectBelonging>Adopted</objectBelonging>
  <configurationExtensionPurpose>Customization</configurationExtensionPurpose>
  <languages uuid="30000000-0000-4000-8000-000000000002">
    <name>English</name>
    <synonym><key>en</key><value>English</value></synonym>
    <languageCode>en</languageCode>
  </languages>
  <commonForms>CommonForm.ProbeForm</commonForms>
</mdclass:Configuration>
"#,
    );
    write(
        &extension,
        "src/CommonForms/ProbeForm/ProbeForm.mdo",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:CommonForm xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" xmlns:mdclassExtension="http://g5.1c.ru/v8/dt/metadata/mdclass/extension" uuid="{ext_form_uuid}" extendedConfigurationObject="{base_form_uuid}">
  <name>ProbeForm</name>
  <objectBelonging>Adopted</objectBelonging>
  <extension xsi:type="mdclassExtension:BasicFormExtension">
    <extendedConfigurationObject>Checked</extendedConfigurationObject>
    <form>Extended</form>
  </extension>
  <usePurposes>PersonalComputer</usePurposes>
</mdclass:CommonForm>
"#
        ),
    );
    write(
        &extension,
        "src/CommonForms/ProbeForm/Form.form",
        base_form_xml,
    );
    write(
        &extension,
        "src/CommonForms/ProbeForm/BaseForm/Form.form",
        base_form_xml,
    );

    write(
        &ext_dict,
        "DT-INF/DEPENDENT.PMF",
        "Manifest-Version: 1.0\nParent-Project: ExtProj\n",
    );
    write(
        &ext_dict,
        "src/Languages/Romanian/Romanian.tlx",
        include_str!("fixtures/translation-tlx/Romanian.tlx"),
    );

    write(
        &base_dict,
        "DT-INF/DEPENDENT.PMF",
        "Manifest-Version: 1.0\nParent-Project: MainBase\n",
    );
    write(
        &base_dict,
        "src/Languages/Romanian/Romanian.tlx",
        include_str!("fixtures/translation-tlx/Romanian.tlx"),
    );
    write(
        &base_dict,
        "src/CommonForms/ProbeForm/Form_ro.lstr",
        "Title=Titlu din baza\n",
    );

    let run = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "translate",
            extension.to_str().unwrap(),
            "--source-format",
            "edt",
            "--source-profile",
            "edt-2025.2.3-xml-2.20",
            "--mode",
            "interface",
            "--source-language",
            "en",
            "--target-language",
            "ro",
            "--dictionary-project",
            ext_dict.to_str().unwrap(),
            "--dictionary-project",
            base_dict.to_str().unwrap(),
            "--base",
            base.to_str().unwrap(),
            "--base-owner",
            "MainBase",
            "--output",
            output.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    let _ = report(run, true);

    let translated_form =
        fs::read_to_string(output.join("src/CommonForms/ProbeForm/Form.form")).unwrap();
    assert!(
        translated_form.contains("<key>ro</key>")
            && translated_form.contains("<value>Titlu din baza</value>"),
        "expected adopted form title inherited from inline-localized base:\n{translated_form}"
    );
    assert!(
        translated_form.contains("<value>Untranslated Note</value>"),
        "expected base .settings fillEmptyInterfaceTranslationFromSource fallback:\n{translated_form}"
    );
    // Raw base on disk must remain untouched.
    assert_eq!(
        fs::read_to_string(base.join("src/CommonForms/ProbeForm/Form.form")).unwrap(),
        base_form_xml
    );
}

#[test]
fn folded_edt_keys_preserve_the_assignment_context() {
    let scratch = crate::common::temp_dir("translation-cli-folded-assignment");
    let input = scratch.join("input");
    let module = source(&input, "edt");
    let dict = scratch.join("dictionary");
    dictionary(&dict, "Method.Caption.NStr.Failed.Lines=Old\n");
    fs::write(
        input.join(&module),
        "Function Caption() Export\n Detail = Text.Describe(NStr(\"en = 'Failed'\"));\nEndFunction\n",
    ).unwrap();
    let output = scratch.join("output");
    report(
        run(
            &input,
            &dict,
            "edt",
            &["--folded-keys", "--fill-empty-from-source", "--output"],
            Some(&output),
        ),
        true,
    );
    assert!(
        fs::read_to_string(output.join(module))
            .unwrap()
            .contains("ro = 'Failed'")
    );
}

#[test]
fn fill_empty_from_source_populates_missing_captions_and_nstr_in_both_formats() {
    let scratch = crate::common::temp_dir("translation-cli-fill-empty-from-source");
    let dict = scratch.join("dictionary");
    dictionary(&dict, "Irrelevant=Value\n");

    for format in ["xml", "edt"] {
        let input = scratch.join(format!("src-{format}"));
        let module = source(&input, format);
        let config_path = if format == "xml" {
            write(
                &input,
                "Configuration.xml",
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>PortableConfig</Name><Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Portable Orders</v8:content></v8:item></Synonym></Properties><ChildObjects><Language>English</Language><Language>Romanian</Language></ChildObjects></Configuration></MetaDataObject>"#,
            );
            "Configuration.xml"
        } else {
            write(
                &input,
                "src/Configuration/Configuration.mdo",
                r#"<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="10000000-0000-4000-8000-000000000001"><name>PortableConfig</name><synonym><key>en</key><value>Portable Orders</value></synonym><languages><name>English</name><languageCode>en</languageCode></languages><languages><name>Romanian</name><languageCode>ro</languageCode></languages></mdclass:Configuration>"#,
            );
            "src/Configuration/Configuration.mdo"
        };
        let output = scratch.join(format!("out-{format}"));

        let blocked = report(
            interface_command(&input, &dict, format)
                .args(["--strict", "--output"])
                .arg(&output)
                .output()
                .unwrap(),
            false,
        );
        assert!(
            blocked["inventory"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| entry["status"] == "missing"),
            "{format}: {blocked}"
        );
        assert!(!output.exists());

        let applied = report(
            interface_command(&input, &dict, format)
                .args(["--strict", "--fill-empty-from-source", "--output"])
                .arg(&output)
                .output()
                .unwrap(),
            true,
        );
        let entries = applied["inventory"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{format}: {applied}");
        assert!(
            entries.iter().all(|entry| entry["status"] == "translated"),
            "{format}: {applied}"
        );
        let translated_module = fs::read_to_string(output.join(&module)).unwrap();
        assert!(
            translated_module.contains("ro = 'Order %1'"),
            "{format} expected source fallback in NStr:\n{translated_module}"
        );
        let translated_config = fs::read_to_string(output.join(config_path)).unwrap();
        assert!(
            translated_config.contains("Portable Orders")
                && (translated_config.contains("<key>ro</key>")
                    || translated_config.contains("<v8:lang>ro</v8:lang>")),
            "{format} expected caption fallback:\n{translated_config}"
        );
    }

    let model_cmd = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args([
            "translate",
            scratch.join("src-xml").to_str().unwrap(),
            "--source-format",
            "xml",
            "--source-profile",
            "xml-2.20",
            "--mode",
            "model",
            "--source-language",
            "ru",
            "--target-language",
            "en",
            "--dictionary-project",
            dict.to_str().unwrap(),
            "--fill-empty-from-source",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    let model_report = report(model_cmd, false);
    assert!(
        model_report["errors"][0]
            .as_str()
            .unwrap()
            .contains("--fill-empty-from-source requires interface translation"),
        "{model_report}"
    );
}

#[test]
fn allow_unmapped_resources_unblocks_strict_output_without_masking_missing_entries() {
    let scratch = crate::common::temp_dir("translation-cli-allow-unmapped");
    let input = scratch.join("edt");
    let _module = source(&input, "edt");
    write(
        &input,
        "src/Catalogs/Orders/Help/en.html",
        "<html>Help</html>",
    );
    write(
        &input,
        "src/CommonTemplates/Schema/Template.dcss",
        "<DataCompositionSchema/>",
    );
    write(
        &input,
        "src/CommonTemplates/PlainText/Template.txt",
        "Plain text template",
    );
    let dict = scratch.join("dictionary");
    dictionary(&dict, DICTIONARY);

    let blocked_output = scratch.join("blocked");
    let blocked = report(
        interface_command(&input, &dict, "edt")
            .args(["--strict", "--output"])
            .arg(&blocked_output)
            .output()
            .unwrap(),
        false,
    );
    assert!(
        blocked["errors"][0]
            .as_str()
            .unwrap()
            .contains("translation blocked by 3 report entries"),
        "{blocked}"
    );
    assert!(!blocked_output.exists());

    let allowed_output = scratch.join("allowed");
    let allowed = report(
        interface_command(&input, &dict, "edt")
            .args(["--strict", "--allow-unmapped-resources", "--output"])
            .arg(&allowed_output)
            .output()
            .unwrap(),
        true,
    );
    assert!(allowed["ok"].as_bool().unwrap());
    assert_eq!(
        fs::read_to_string(allowed_output.join("src/CommonTemplates/Schema/Template.dcss"))
            .unwrap(),
        "<DataCompositionSchema/>"
    );

    // Alias --allow-unsupported works identically, and missing entries still block --strict.
    let still_blocked = scratch.join("still-blocked");
    let missing_dict = scratch.join("empty-dictionary");
    dictionary(&missing_dict, "Irrelevant=Value\n");
    let refused = report(
        interface_command(&input, &missing_dict, "edt")
            .args(["--strict", "--allow-unsupported", "--output"])
            .arg(&still_blocked)
            .output()
            .unwrap(),
        false,
    );
    assert!(!refused["ok"].as_bool().unwrap());
    assert!(!still_blocked.exists());
}
