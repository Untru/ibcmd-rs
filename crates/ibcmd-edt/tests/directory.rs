use ibcmd_edt::{
    ConversionOptions, Project, ReaderLimits, TRANSLATION_STORAGES_PATH, edt_to_xml,
    read_directory_source, read_xml_source, xml_to_edt,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree, publish_new_with_limits};
fn options() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.21".into(),
        runtime_version: Some("8.5.1".into()),
    }
}
fn fixture() -> std::path::PathBuf {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/subsystem-ci/src"
    )
    .into()
}
fn source() -> SourceTree {
    read_xml_source(fixture(), ReaderLimits::default()).unwrap()
}
#[test]
fn generated_project_uses_installed_edt_configuration_builders_and_natures() {
    let tree = xml_to_edt(&source(), &options()).unwrap().tree;
    let descriptor = tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == ".project")
        .unwrap();
    let text = std::str::from_utf8(descriptor.bytes()).unwrap();
    assert_eq!(text.matches("<buildCommand>").count(), 1);
    assert_eq!(text.matches("<nature>").count(), 2);
    let configuration = text
        .find("com._1c.g5.v8.dt.core.V8ConfigurationNature")
        .unwrap();
    let xtext = text
        .find("org.eclipse.xtext.ui.shared.xtextNature")
        .unwrap();
    assert!(configuration < xtext);
    assert!(text.contains("org.eclipse.xtext.ui.shared.xtextBuilder"));
    assert!(!text.contains("com.e1c.langtool"));
}

#[test]
fn ordinary_edt_root_refuses_extension_nature_without_a_base_project() {
    let temp = tempfile::tempdir().unwrap();
    let generated = xml_to_edt(&source(), &options()).unwrap().tree;
    let tree = SourceTree::new(
        generated
            .entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect(),
    )
    .unwrap();
    let path = temp.path().join("edt");
    publish_new_with_limits(&tree, &path, ReaderLimits::default()).unwrap();
    let descriptor = path.join(".project");
    let original = std::fs::read_to_string(&descriptor).unwrap();
    std::fs::write(
        &descriptor,
        original.replace("V8ConfigurationNature", "V8ExtensionNature"),
    )
    .unwrap();
    assert_eclipse_nature_mismatch(&path);
}

fn assert_eclipse_nature_mismatch(path: &std::path::Path) {
    let tree = read_xml_source(path, ReaderLimits::default()).unwrap();
    let Err(memory) = edt_to_xml(&Project::from_tree(tree).unwrap(), &options()) else {
        panic!("in-memory conversion accepted a mismatched Eclipse nature");
    };
    let Err(directory) = read_directory_source(path).unwrap().edt_to_xml(&options()) else {
        panic!("directory conversion accepted a mismatched Eclipse nature");
    };
    for error in [memory, directory] {
        assert!(
            error.to_string().contains("Eclipse project nature"),
            "{error}"
        );
    }
}

#[test]
fn native_edt_default_script_and_extension_manifest_are_checked_in_both_routes() {
    let temp = tempfile::tempdir().unwrap();
    let generated = xml_to_edt(&source(), &options()).unwrap().tree;
    let stripped = SourceTree::new(
        generated
            .entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect(),
    )
    .unwrap();
    let path = temp.path().join("edt");
    publish_new_with_limits(&stripped, &path, ReaderLimits::default()).unwrap();
    let descriptor = path.join("src/Configuration/Configuration.mdo");
    let source_text = std::fs::read_to_string(&descriptor).unwrap();
    let sparse_source = source_text
        .split_inclusive('\n')
        .filter(|line| !line.trim_start().starts_with("<scriptVariant>"))
        .collect::<String>();
    std::fs::write(descriptor, &sparse_source).unwrap();
    let read_memory =
        || Project::from_tree(read_xml_source(&path, ReaderLimits::default()).unwrap()).unwrap();
    let memory = edt_to_xml(&read_memory(), &options()).unwrap().tree;
    let directory = read_directory_source(&path)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    let output = temp.path().join("out");
    directory.publish_new(&output).unwrap();
    assert_eq!(
        memory,
        read_xml_source(&output, ReaderLimits::default()).unwrap()
    );
    let config = memory
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "Configuration.xml")
        .unwrap();
    assert!(
        std::str::from_utf8(config.bytes())
            .unwrap()
            .contains("<ScriptVariant>English</ScriptVariant>")
    );

    let manifest = path.join("DT-INF/PROJECT.PMF");
    let base = std::fs::read_to_string(&manifest).unwrap();
    for (field, expected) in [
        (
            "Base-Project: Base\n",
            "requires an extension configuration root",
        ),
        ("Base-Project: \n", "empty Base-Project"),
        (
            "Base-Project: Base\nBase-Project: Other\n",
            "duplicate Base-Project",
        ),
    ] {
        std::fs::write(&manifest, format!("{base}\n{field}")).unwrap();
        let memory_error = edt_to_xml(&read_memory(), &options()).err().unwrap();
        let directory_error = read_directory_source(&path)
            .unwrap()
            .edt_to_xml(&options())
            .err()
            .unwrap();
        assert!(
            memory_error.to_string().contains(expected),
            "{memory_error}"
        );
        assert!(
            directory_error.to_string().contains(expected),
            "{directory_error}"
        );
    }
}

#[test]
fn bound_edt_language_projects_have_identical_memory_and_directory_outputs() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("edt");
    let source = project.join("src/Configuration");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir(project.join("DT-INF")).unwrap();
    std::fs::write(
        source.join("Configuration.mdo"),
        include_bytes!("fixtures/bound-language/Configuration.mdo"),
    )
    .unwrap();
    std::fs::write(
        project.join("DT-INF/PROJECT.PMF"),
        b"Base-Project: ExtensionBase\nRuntime-Version: 8.5.1\nManifest-Version: 1.0\n",
    )
    .unwrap();
    let controls = "<projectDescription><name>TranslationProbe</name><buildSpec><buildCommand><name>org.eclipse.xtext.ui.shared.xtextBuilder</name></buildCommand></buildSpec><natures><nature>com._1c.g5.v8.dt.core.V8ExtensionNature</nature><nature>org.eclipse.xtext.ui.shared.xtextNature</nature></natures></projectDescription>";
    std::fs::write(project.join(".project"), controls).unwrap();

    std::fs::write(project.join("README.md"), "# Fixture project\n").unwrap();
    std::fs::create_dir(project.join(".settings")).unwrap();
    std::fs::create_dir(project.join("docs")).unwrap();
    std::fs::write(
        project.join(".settings/com.e1c.v8codestyle.bsl.prefs"),
        "eclipse.preferences.version=1\n",
    )
    .unwrap();
    std::fs::write(project.join("docs/guide.md"), "# Guide\n").unwrap();
    let owned_dir = project.join("src/CommonModules/SparseModule");
    std::fs::create_dir_all(&owned_dir).unwrap();
    std::fs::write(
        owned_dir.join("SparseModule.mdo"),
        r#"<mdclass:CommonModule xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="33333333-3333-4333-8333-333333333333">
  <name>SparseModule</name>
  <server>true</server>
  <externalConnection>false</externalConnection>
  <clientOrdinaryApplication>false</clientOrdinaryApplication>
</mdclass:CommonModule>"#,
    ).unwrap();
    let module_dir = project.join("src/CommonModules/ProbeModule");
    std::fs::create_dir_all(&module_dir).unwrap();
    let descriptor = module_dir.join("ProbeModule.mdo");
    let module_source = r#"<mdclass:CommonModule xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" xmlns:ext="http://g5.1c.ru/v8/dt/metadata/mdclass/extension" uuid="11111111-1111-4111-8111-111111111111" extendedConfigurationObject="22222222-2222-4222-8222-222222222222">
  <name>ProbeModule</name>
  <objectBelonging>Adopted</objectBelonging>
  <extension xsi:type="ext:CommonModuleExtension">
    <extendedConfigurationObject>Checked</extendedConfigurationObject>
    <module>Extended</module>
    <server>Checked</server>
    <externalConnection>Checked</externalConnection>
    <clientOrdinaryApplication>Checked</clientOrdinaryApplication>
  </extension>
  <server>true</server>
  <externalConnection>true</externalConnection>
  <clientOrdinaryApplication>true</clientOrdinaryApplication>
</mdclass:CommonModule>"#;
    std::fs::write(&descriptor, module_source).unwrap();
    let body = "Procedure Probe() Export\nEndProcedure\n";
    std::fs::write(module_dir.join("Module.bsl"), body).unwrap();

    let input =
        Project::from_tree(read_xml_source(&project, ReaderLimits::default()).unwrap()).unwrap();
    let memory = edt_to_xml(&input, &options()).unwrap().tree;
    let directory = read_directory_source(&project)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    assert_eq!(
        memory,
        read_xml_source(directory.stage_root(), ReaderLimits::default()).unwrap()
    );
    let module = memory
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "CommonModules/ProbeModule.xml")
        .unwrap();
    assert!(
        directory
            .accounting
            .iter()
            .any(|entry| entry.path == "README.md")
    );
    assert!(
        !memory
            .entries()
            .iter()
            .any(|entry| entry.path().as_str() == "README.md")
    );
    let text = std::str::from_utf8(module.bytes()).unwrap();
    for property in [
        "<ObjectBelonging>Adopted</ObjectBelonging>",
        "<ExtendedConfigurationObject>22222222-2222-4222-8222-222222222222</ExtendedConfigurationObject>",
        "<Server>true</Server>",
        "<ExternalConnection>true</ExternalConnection>",
        "<ClientOrdinaryApplication>true</ClientOrdinaryApplication>",
    ] {
        assert!(text.contains(property), "{text}");
    }
    assert!(!text.contains("<Privileged>"));
    assert!(!text.contains("<Global>"));
    assert!(!text.contains("<Synonym"));
    assert!(text.contains("<xr:Property>Module</xr:Property>"));
    assert!(text.contains("<xr:State>Extended</xr:State>"));
    assert!(text.contains(
        "<InternalInfo>\r\n\t\t\t<xr:PropertyState>\r\n\t\t\t\t<xr:Property>Module</xr:Property>"
    ));
    assert!(!text.contains("<ReturnValuesReuse>"));
    let module_bsl = memory
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "CommonModules/ProbeModule/Ext/Module.bsl")
        .unwrap();
    assert_eq!(
        std::str::from_utf8(module_bsl.bytes())
            .unwrap()
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n"),
        body
    );

    let inconsistent =
        module_source.replace("<server>Checked</server>", "<server>Extended</server>");
    std::fs::write(&descriptor, inconsistent).unwrap();
    let input =
        Project::from_tree(read_xml_source(&project, ReaderLimits::default()).unwrap()).unwrap();
    assert!(
        edt_to_xml(&input, &options())
            .unwrap_err()
            .to_string()
            .contains("unsupported CommonModuleExtension value server")
    );
    let checked_reuse = module_source
        .replace(
            "</extension>",
            "<returnValuesReuse>Checked</returnValuesReuse></extension>",
        )
        .replace(
            "</mdclass:CommonModule>",
            "<returnValuesReuse>DontUse</returnValuesReuse></mdclass:CommonModule>",
        );
    std::fs::write(&descriptor, checked_reuse).unwrap();
    let input =
        Project::from_tree(read_xml_source(&project, ReaderLimits::default()).unwrap()).unwrap();
    let checked = edt_to_xml(&input, &options()).unwrap().tree;
    let module = checked
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "CommonModules/ProbeModule.xml")
        .unwrap();
    assert!(
        std::str::from_utf8(module.bytes())
            .unwrap()
            .contains("<ReturnValuesReuse>DontUse</ReturnValuesReuse>")
    );

    let implicit_module = module_source.replace("<module>Extended</module>", "");
    std::fs::write(&descriptor, implicit_module).unwrap();
    let input =
        Project::from_tree(read_xml_source(&project, ReaderLimits::default()).unwrap()).unwrap();
    let implicit = edt_to_xml(&input, &options()).unwrap().tree;
    assert_eq!(implicit, memory);
    std::fs::write(&descriptor, module_source).unwrap();
    std::fs::remove_file(module_dir.join("Module.bsl")).unwrap();
    let input =
        Project::from_tree(read_xml_source(&project, ReaderLimits::default()).unwrap()).unwrap();
    let empty = edt_to_xml(&input, &options()).unwrap().tree;
    assert!(
        !empty
            .entries()
            .iter()
            .any(|entry| entry.path().as_str().ends_with("/Module.bsl"))
    );
    let empty_metadata = empty
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "CommonModules/ProbeModule.xml")
        .unwrap();
    assert!(
        std::str::from_utf8(empty_metadata.bytes())
            .unwrap()
            .contains("<xr:Property>Module</xr:Property>")
    );
    std::fs::write(module_dir.join("Module.bsl"), body).unwrap();

    let owned = memory
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "CommonModules/SparseModule.xml")
        .unwrap();
    let owned_xml = std::str::from_utf8(owned.bytes()).unwrap();
    assert!(owned_xml.contains("<ExternalConnection>false</ExternalConnection>"));
    assert!(owned_xml.contains("<ClientOrdinaryApplication>false</ClientOrdinaryApplication>"));

    let Err(memory_reverse) = xml_to_edt(&memory, &options()) else {
        panic!("in-memory reverse conversion accepted an extension");
    };
    let Err(directory_reverse) = read_directory_source(directory.stage_root())
        .unwrap()
        .xml_to_edt(&options())
    else {
        panic!("directory reverse conversion accepted an extension");
    };
    for error in [memory_reverse, directory_reverse] {
        assert!(
            error
                .to_string()
                .contains("XML to EDT extension conversion is unsupported"),
            "{error}"
        );
    }
    let language = memory
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "Languages/Русский.xml")
        .unwrap();
    let language = std::str::from_utf8(language.bytes()).unwrap();
    assert!(language.contains(r#"<Language uuid="a64183e6-bc97-40b6-adb7-d34642ec4698">"#));
    assert!(language.contains("<ExtendedConfigurationObject>5e1de031-9c61-47ac-b146-9c87c0df392f</ExtendedConfigurationObject>"));
    std::fs::write(
        project.join(".project"),
        controls.replace("V8ExtensionNature", "V8ConfigurationNature"),
    )
    .unwrap();
    let input =
        Project::from_tree(read_xml_source(&project, ReaderLimits::default()).unwrap()).unwrap();
    assert!(edt_to_xml(&input, &options()).is_ok());
    assert!(
        read_directory_source(&project)
            .unwrap()
            .edt_to_xml(&options())
            .is_ok()
    );
}
#[test]
fn disk_and_memory_both_routes_have_identical_outputs_models_and_accounting() {
    let root = tempfile::tempdir().unwrap();
    let memory = xml_to_edt(&source(), &options()).unwrap();
    let directory = read_directory_source(fixture())
        .unwrap()
        .xml_to_edt(&options())
        .unwrap();
    assert_eq!(
        serde_json::to_value(&directory.canonical).unwrap(),
        serde_json::to_value(&memory.canonical).unwrap()
    );
    assert_eq!(directory.extensions, memory.extensions);
    let disposition = |value| match value {
        ibcmd_edt::Disposition::Converted => "converted",
        ibcmd_edt::Disposition::Retained => "retained",
    };
    assert_eq!(
        directory
            .accounting
            .iter()
            .map(|file| (file.path.clone(), disposition(file.disposition)))
            .collect::<Vec<_>>(),
        memory
            .accounting
            .iter()
            .map(|file| (file.path.to_string(), disposition(file.disposition)))
            .collect::<Vec<_>>()
    );
    let edt = root.path().join("edt");
    directory.publish_new(&edt).unwrap();
    assert_eq!(
        read_xml_source(&edt, ReaderLimits::default()).unwrap(),
        memory.tree
    );
    let returned = read_directory_source(&edt)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    let xml = root.path().join("xml");
    returned.publish_new(&xml).unwrap();
    assert_eq!(
        read_xml_source(&xml, ReaderLimits::default()).unwrap(),
        source()
    );
    assert_eq!(
        serde_json::to_value(&returned.canonical).unwrap(),
        serde_json::to_value(
            &edt_to_xml(&Project::from_tree(memory.tree).unwrap(), &options())
                .unwrap()
                .canonical
        )
        .unwrap()
    );
    assert!(returned.publish_new(&xml).is_err());
}
#[test]
fn translation_storage_order_is_preserved_in_edt_without_changing_designer_conversion() {
    let root = tempfile::tempdir().unwrap();
    let original = source();
    let generated = xml_to_edt(&original, &options()).unwrap().tree;
    let settings = SourceEntry::from_bytes(
        SourcePath::new(TRANSLATION_STORAGES_PATH).unwrap(),
        b"read: [context:interface]\n".to_vec(),
    )
    .unwrap();
    for retained in [true, false] {
        let edt = root.path().join(format!("edt-{retained}"));
        let xml = root.path().join(format!("xml-{retained}"));
        let entries: Vec<_> = generated
            .entries()
            .iter()
            .filter(|entry| retained || !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect();
        let baseline = edt_to_xml(
            &Project::from_tree(SourceTree::new(entries.clone()).unwrap()).unwrap(),
            &options(),
        )
        .unwrap();
        let tree =
            SourceTree::new(entries.into_iter().chain([settings.clone()]).collect()).unwrap();
        let memory = edt_to_xml(&Project::from_tree(tree.clone()).unwrap(), &options()).unwrap();
        assert_eq!(memory.tree, baseline.tree);
        publish_new_with_limits(&tree, &edt, ReaderLimits::default()).unwrap();
        let disk = read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&options())
            .unwrap();
        assert!(
            disk.accounting
                .iter()
                .any(|file| file.path == TRANSLATION_STORAGES_PATH)
        );
        assert!(
            memory
                .accounting
                .iter()
                .any(|file| file.path.as_str() == TRANSLATION_STORAGES_PATH)
        );
        disk.publish_new(&xml).unwrap();
        assert_eq!(
            read_xml_source(&xml, ReaderLimits::default()).unwrap(),
            baseline.tree
        );
        assert_eq!(
            std::fs::read(edt.join(TRANSLATION_STORAGES_PATH)).unwrap(),
            settings.bytes()
        );
    }
}

#[test]
fn stripped_provenance_disk_route_matches_the_public_typed_memory_route() {
    let root = tempfile::tempdir().unwrap();
    let generated = xml_to_edt(&source(), &options()).unwrap().tree;
    let stripped = SourceTree::new(
        generated
            .entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect(),
    )
    .unwrap();
    let memory = edt_to_xml(&Project::from_tree(stripped.clone()).unwrap(), &options()).unwrap();
    let edt = root.path().join("edt");
    publish_new_with_limits(&stripped, &edt, ReaderLimits::default()).unwrap();
    let directory = read_directory_source(&edt)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    let xml = root.path().join("xml");
    directory.publish_new(&xml).unwrap();
    assert_eq!(
        read_xml_source(xml, ReaderLimits::default()).unwrap(),
        memory.tree
    );
}
#[test]
fn unknown_source_files_and_changed_or_forged_provenance_are_not_waived() {
    let root = tempfile::tempdir().unwrap();
    let native = root.path().join("native");
    publish_new_with_limits(&source(), &native, ReaderLimits::default()).unwrap();
    std::fs::write(native.join("unclaimed.bin"), b"unsupported body").unwrap();
    assert!(
        read_directory_source(&native)
            .unwrap()
            .xml_to_edt(&options())
            .is_err()
    );
    let edt = root.path().join("edt");
    let generated = xml_to_edt(&source(), &options()).unwrap();
    publish_new_with_limits(&generated.tree, &edt, ReaderLimits::default()).unwrap();
    std::fs::write(
        edt.join("DT-INF/PROJECT.PMF"),
        b"Manifest-Version: 1.0\r\nRuntime-Version: 8.5.1\r\n\r\n",
    )
    .unwrap();
    assert!(
        read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&options())
            .unwrap_err()
            .to_string()
            .contains("stale provenance")
    );
    let manifest = edt.join(".ibcmd-provenance/manifest.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    use sha2::{Digest, Sha256};
    value["generated"]["DT-INF/PROJECT.PMF"] = serde_json::Value::String(format!(
        "{:x}",
        Sha256::digest(std::fs::read(edt.join("DT-INF/PROJECT.PMF")).unwrap())
    ));
    // Forging a lexical-only PMF edit is still permitted only because complete
    // current typed semantics and the independently decoded original match.
    std::fs::write(&manifest, serde_json::to_vec(&value).unwrap()).unwrap();
    let restored = read_directory_source(&edt)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    assert_eq!(
        serde_json::to_value(&restored.canonical).unwrap(),
        serde_json::to_value(&generated.canonical).unwrap()
    );
    std::fs::write(
        edt.join(".ibcmd-provenance/xml/unknown.bin"),
        b"extra original",
    )
    .unwrap();
    assert!(
        read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&options())
            .is_err()
    );
}
#[test]
fn forged_generated_hash_cannot_hide_a_real_metadata_edit() {
    let root = tempfile::tempdir().unwrap();
    let edt = root.path().join("edt");
    let generated = xml_to_edt(&source(), &options()).unwrap();
    publish_new_with_limits(&generated.tree, &edt, ReaderLimits::default()).unwrap();
    let path = "src/Configuration/Configuration.mdo";
    let original = std::fs::read_to_string(edt.join(path)).unwrap();
    let edited = original.replace(
        "<name>Конфигурация</name>",
        "<name>EditedConfiguration</name>",
    );
    assert_ne!(original, edited);
    std::fs::write(edt.join(path), &edited).unwrap();
    let manifest_path = edt.join(".ibcmd-provenance/manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    use sha2::{Digest, Sha256};
    manifest["generated"][path] =
        serde_json::Value::String(format!("{:x}", Sha256::digest(edited.as_bytes())));
    std::fs::write(manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(
        read_directory_source(&edt)
            .unwrap()
            .edt_to_xml(&options())
            .unwrap_err()
            .to_string()
            .contains("stale provenance")
    );
}
#[test]
fn qualified_or_namespace_rebound_eclipse_controls_are_not_consumed_by_local_name() {
    let root = tempfile::tempdir().unwrap();
    let generated = xml_to_edt(&source(), &options()).unwrap().tree;
    let stripped = SourceTree::new(
        generated
            .entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect(),
    )
    .unwrap();
    let original = std::str::from_utf8(
        stripped
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == ".project")
            .unwrap()
            .bytes(),
    )
    .unwrap();
    let cases = [
        original.replace("projectDescription", "xml:projectDescription"),
        original
            .replace("<name>", "<xml:name>")
            .replace("</name>", "</xml:name>"),
        original.replace("projectDescription", "x:projectDescription"),
        original
            .replace(
                "<projectDescription>",
                "<x:projectDescription xmlns:x='urn:custom'>",
            )
            .replace("</projectDescription>", "</x:projectDescription>"),
        original.replace(
            "<projectDescription>",
            "<projectDescription xmlns='urn:custom'>",
        ),
        original
            .replace("<name>", "<x:name>")
            .replace("</name>", "</x:name>"),
        original.replace("<buildSpec>", "<buildSpec xmlns='urn:custom'>"),
    ];
    for (index, project) in cases.iter().enumerate() {
        let path = root.path().join(format!("case-{index}"));
        publish_new_with_limits(&stripped, &path, ReaderLimits::default()).unwrap();
        std::fs::write(path.join(".project"), project).unwrap();
        assert!(
            read_directory_source(&path)
                .unwrap()
                .edt_to_xml(&options())
                .is_err()
        );
        let memory = read_xml_source(&path, ReaderLimits::default()).unwrap();
        assert!(edt_to_xml(&Project::from_tree(memory).unwrap(), &options()).is_err());
    }
}
