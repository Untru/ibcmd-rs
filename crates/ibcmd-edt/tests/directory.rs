#[path = "support/adopted_chart.rs"]
mod adopted_chart;
#[path = "support/catalog_sidecars.rs"]
mod catalog_sidecars;
use adopted_chart::adopted_chart_input;
use ibcmd_edt::{
    ConversionOptions, Project, ReaderLimits, TRANSLATION_STORAGES_PATH, edt_project_intent,
    edt_to_xml, read_directory_source, read_xml_source, xml_to_edt,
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

fn extension_adoption_fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extension-adoption")
}

fn assert_adoption_fixture(actual: &SourceTree, expected: &SourceTree) {
    let actual_paths: Vec<_> = actual.entries().iter().map(SourceEntry::path).collect();
    let expected_paths: Vec<_> = expected.entries().iter().map(SourceEntry::path).collect();
    assert_eq!(actual_paths, expected_paths);
    for (actual, expected) in actual.entries().iter().zip(expected.entries()) {
        if actual == expected {
            continue;
        }
        let differing_line = actual
            .bytes()
            .split(|byte| *byte == b'\n')
            .zip(expected.bytes().split(|byte| *byte == b'\n'))
            .enumerate()
            .find(|(_, (actual, expected))| actual != expected);
        if let Some((index, (actual_line, expected_line))) = differing_line {
            panic!(
                "{} line {} differs: got {:?}, expected {:?}",
                actual.path(),
                index + 1,
                String::from_utf8_lossy(actual_line),
                String::from_utf8_lossy(expected_line)
            );
        }
        panic!("{} differs from the adoption fixture", actual.path());
    }
}

fn replace_fixture_source(source: &SourceTree, path: &str, bytes: &[u8]) -> Project {
    let entries = source.entries().iter().map(|entry| {
        if entry.path().as_str() == path {
            SourceEntry::from_bytes(entry.path().clone(), bytes.to_vec()).unwrap()
        } else {
            entry.clone()
        }
    });
    Project::from_tree(SourceTree::new(entries.collect()).unwrap()).unwrap()
}

fn compound_adoption_input() -> Project {
    let fixture = extension_adoption_fixture();
    let directory = fixture.join("edt");
    let source = read_xml_source(&directory, ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(directory.join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            concat!(
                "<accumulationRegisters>AccumulationRegister.ProbeBalance</accumulationRegisters>",
                "<accumulationRegisters>AccumulationRegister.ProbeTurns</accumulationRegisters>",
                "<informationRegisters>InformationRegister.ProbeHistory</informationRegisters>",
                "<exchangePlans>ExchangePlan.ProbeExchange</exchangePlans>",
                "<catalogs>Catalog.ProbeCatalog</catalogs>",
                "<documents>Document.ProbeDocument</documents>",
                "<dataProcessors>DataProcessor.ProbeProcessor</dataProcessors>",
                "<documentJournals>DocumentJournal.ProbeJournal</documentJournals>",
                "</mdclass:Configuration>",
            ),
        );
    let updated = replace_fixture_source(&source, config_path, config.as_bytes());
    let added = read_xml_source(fixture.join("adopted-compound"), ReaderLimits::default()).unwrap();
    let entries = updated
        .tree()
        .entries()
        .iter()
        .cloned()
        .chain(added.entries().iter().map(|e| {
            e.with_path(SourcePath::new(format!("src/{}", e.path())).unwrap())
                .unwrap()
        }));
    Project::from_tree(SourceTree::new(entries.collect()).unwrap()).unwrap()
}

#[test]
fn adopted_object_module_presence_extends_even_an_empty_module() {
    const EDT_DESCRIPTOR: &str = "src/DataProcessors/ProbeProcessor/ProbeProcessor.mdo";
    const EDT_MODULE: &str = "src/DataProcessors/ProbeProcessor/ObjectModule.bsl";
    const XML_DESCRIPTOR: &str = "DataProcessors/ProbeProcessor.xml";
    const XML_MODULE: &str = "DataProcessors/ProbeProcessor/Ext/ObjectModule.bsl";
    let source = compound_adoption_input();
    let descriptor = source
        .tree()
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == EDT_DESCRIPTOR)
        .unwrap();
    let explicit_state = std::str::from_utf8(descriptor.bytes()).unwrap().replace(
        "<extension xsi:type=\"mdclassExtension:DataProcessorExtension\">",
        concat!(
            "<extension xsi:type=\"mdclassExtension:DataProcessorExtension\">",
            "<objectModule>Extended</objectModule>",
        ),
    );
    for (declared, present) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut entries: Vec<_> = source
            .tree()
            .entries()
            .iter()
            .filter(|entry| entry.path().as_str() != EDT_MODULE)
            .cloned()
            .collect();
        if declared {
            let descriptor = entries
                .iter_mut()
                .find(|entry| entry.path().as_str() == EDT_DESCRIPTOR)
                .unwrap();
            *descriptor = SourceEntry::from_bytes(
                descriptor.path().clone(),
                explicit_state.as_bytes().to_vec(),
            )
            .unwrap();
        }
        if present {
            entries.push(
                SourceEntry::from_bytes(SourcePath::new(EDT_MODULE).unwrap(), vec![]).unwrap(),
            );
        }
        let project = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
        let result = edt_to_xml(&project, &options()).unwrap();
        let output = |path| {
            result
                .tree
                .entries()
                .iter()
                .find(|entry| entry.path().as_str() == path)
                .map(SourceEntry::bytes)
        };
        let metadata = std::str::from_utf8(output(XML_DESCRIPTOR).unwrap()).unwrap();
        assert_eq!(
            metadata
                .matches("<xr:Property>ObjectModule</xr:Property>")
                .count(),
            usize::from(declared || present)
        );
        assert_eq!(
            output(XML_MODULE),
            present.then_some(b"\xEF\xBB\xBF".as_slice())
        );
    }
}

#[test]
fn owned_form_applicability_keeps_empty_and_explicit_values() {
    const EDT_DESCRIPTOR: &str = "src/Catalogs/ProbeCatalog/ProbeCatalog.mdo";
    const XML_DESCRIPTOR: &str = "Catalogs/ProbeCatalog/Forms/PurposeProbe.xml";
    const FORM_NAME: &str = "<name>PurposeProbe</name>";
    let source = compound_adoption_input();
    let descriptor = source
        .tree()
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == EDT_DESCRIPTOR)
        .unwrap();
    let descriptor = std::str::from_utf8(descriptor.bytes()).unwrap();
    for (values, platform, mobile) in [
        ("", false, false),
        ("<usePurposes>MobileDevice</usePurposes>", false, true),
        (
            "<usePurposes>PersonalComputer</usePurposes><usePurposes>MobileDevice</usePurposes>",
            true,
            true,
        ),
    ] {
        let edited = descriptor.replace(FORM_NAME, &format!("{FORM_NAME}{values}"));
        let project = replace_fixture_source(source.tree(), EDT_DESCRIPTOR, edited.as_bytes());
        let result = edt_to_xml(&project, &options()).unwrap();
        let output = result
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == XML_DESCRIPTOR)
            .unwrap();
        let xml = std::str::from_utf8(output.bytes()).unwrap();
        assert!(xml.contains("<UsePurposes"));
        assert_eq!(xml.contains(">PlatformApplication</v8:Value>"), platform);
        assert_eq!(
            xml.contains(">MobilePlatformApplication</v8:Value>"),
            mobile
        );
    }
}

#[test]
fn edt_extension_adoption_retains_compound_register_children() {
    let input = compound_adoption_input();
    let memory = edt_to_xml(&input, &options()).unwrap();
    let output = |path: &str| {
        let entry = memory
            .tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == path)
            .unwrap();
        std::str::from_utf8(entry.bytes()).unwrap()
    };
    let balance = output("AccumulationRegisters/ProbeBalance.xml");
    assert!(balance.contains("<RegisterType>Balance</RegisterType>"));
    assert!(balance.contains("<xr:Property>RecordSetModule</xr:Property>"));
    for expected in [
        "<Dimension uuid=",
        "<Resource uuid=",
        "<Attribute uuid=",
        "<v8:Length>20</v8:Length>",
        "<v8:Digits>10</v8:Digits>",
        "<v8:Type>xs:boolean</v8:Type>",
        "b1000000-0000-4000-8000-000000000065",
    ] {
        assert!(balance.contains(expected), "{expected}");
    }
    assert!(
        output("AccumulationRegisters/ProbeTurns.xml")
            .contains("<RegisterType>Turnovers</RegisterType>")
    );
    assert!(
        output("AccumulationRegisters/ProbeBalance/Ext/RecordSetModule.bsl")
            .contains("Procedure Probe")
    );

    let history = output("InformationRegisters/ProbeHistory.xml");
    assert!(
        history.contains("<InformationRegisterPeriodicity>Month</InformationRegisterPeriodicity>")
    );
    assert!(history.contains("<WriteMode>Independent</WriteMode>"));
    assert!(history.contains("<v8:DateFractions>Date</v8:DateFractions>"));
    assert!(output("ExchangePlans/ProbeExchange.xml").contains("<TabularSection uuid="));
    assert!(
        output("ExchangePlans/ProbeExchange.xml")
            .contains("<xr:ThisNode>a1000000-0000-4000-8000-0000000019ff</xr:ThisNode>")
    );
    assert!(
        output("Catalogs/ProbeCatalog.xml")
            .contains("<HierarchyType>HierarchyFoldersAndItems</HierarchyType>")
    );
    assert!(output("Documents/ProbeDocument.xml").contains("<RegisterRecords/>"));
    assert!(
        !memory
            .tree
            .entries()
            .iter()
            .any(|entry| entry.path().as_str().ends_with(".suppress"))
    );
    assert!(
        memory.accounting.iter().any(
            |entry| entry.path.as_str() == "src/Documents/ProbeDocument/ProbeDocument.suppress"
        )
    );
    assert!(output("DataProcessors/ProbeProcessor.xml").contains("<Attribute uuid="));
    assert!(output("DocumentJournals/ProbeJournal.xml").contains("<Column uuid="));

    let exchange = output("ExchangePlans/ProbeExchange.xml");
    assert!(exchange.contains("<xr:ThisNode>a1000000-0000-4000-8000-0000000019ff</xr:ThisNode>"));
    let command = exchange
        .split_once("<Command uuid=")
        .unwrap()
        .1
        .split_once("</Command>")
        .unwrap()
        .0;
    assert!(command.contains("<Name>OwnedAction</Name>"));
    assert!(command.contains("<Group>CommandGroup.AdoptedGroup</Group>"));
    assert!(command.contains("<v8:Type>xs:boolean</v8:Type>"));
    assert!(command.contains("CommonPicture.AdoptedPicture"));
    assert!(!command.contains("<ObjectBelonging>") && !command.contains("<xr:PropertyState>"));
    let catalog = output("Catalogs/ProbeCatalog.xml");
    assert!(catalog.contains("<DefaultListForm/>"));
    assert!(catalog.contains("<xr:Property>DefaultListForm</xr:Property>"));
    let items = output("Catalogs/ProbeCatalog/Ext/Predefined.xml");
    assert!(items.contains("<Code>00000011</Code>"));
    assert!(items.contains("<Code>00000012</Code>"));
    let (folder, nested) = items.split_once("<ChildItems>").unwrap();
    assert!(folder.contains("<ExtensionState>AdoptedCheck</ExtensionState>"));
    assert!(nested.contains("<ExtensionState>Native</ExtensionState>"));

    let journal = output("DocumentJournals/ProbeJournal/Forms/InheritedList/Ext/Form.xml");
    let before = r#"name="OnCreateAtServer" callType="Before">ProbeBefore</Event>"#;
    let after = r#"name="OnCreateAtServer" callType="After">ProbeAfter</Event>"#;
    assert!(journal.find(before).unwrap() < journal.find(after).unwrap());
    assert!(journal.contains("<BaseForm"));
    assert!(
        journal
            .find("<HorizontalAlign>Right</HorizontalAlign>")
            .unwrap()
            < journal
                .find("<HorizontalAlign>Center</HorizontalAlign>")
                .unwrap()
    );
    let form = output("DocumentJournals/ProbeJournal/Forms/InheritedList.xml");
    assert!(form.contains("<xr:Property>Form</xr:Property>"));
    assert!(form.contains("<FormType>Managed</FormType>"));
    let form = output("InformationRegisters/ProbeHistory/Forms/InheritedNewBody/Ext/Form.xml");
    let validate = r#"name="OnCreateAtServer" callType="ChangeAndValidate">ProbeValidate</Event>"#;
    let finish = r#"name="OnCreateAtServer" callType="After">ProbeFinish</Event>"#;
    assert!(form.find(validate).unwrap() < form.find(finish).unwrap());
    assert!(!form.contains("<BaseForm"));
    assert!(
        output("InformationRegisters/ProbeHistory/Forms/InheritedModule/Ext/Form/Module.bsl")
            .contains("ProbeOnlyModule")
    );
    for form_name in ["OrphanModule", "DescriptorOnly"] {
        let descriptor = format!("InformationRegisters/ProbeHistory/Forms/{form_name}");
        let ext_prefix = format!("{descriptor}/Ext/");
        assert!(
            output(&format!("{descriptor}.xml"))
                .contains("<ObjectBelonging>Adopted</ObjectBelonging>")
        );
        assert!(
            memory
                .tree
                .entries()
                .iter()
                .all(|entry| !entry.path().as_str().starts_with(&ext_prefix))
        );
    }

    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    let tree = read_xml_source(disk.stage_root(), ReaderLimits::default()).unwrap();
    assert_adoption_fixture(&tree, &memory.tree);
}

#[test]
fn edt_extension_adoption_renders_native_empty_child_rosters() {
    let fixture = extension_adoption_fixture().join("adopted-compound");
    let input = compound_adoption_input();
    for (descriptor, member, target, ending) in [
        (
            "AccumulationRegisters/ProbeTurns/ProbeTurns.mdo",
            "resources",
            "AccumulationRegisters/ProbeTurns.xml",
            "\t\t<ChildObjects/>\r\n\t</AccumulationRegister>",
        ),
        (
            "ExchangePlans/ProbeExchange/ProbeExchange.mdo",
            "attributes",
            "ExchangePlans/ProbeExchange.xml",
            "\t\t\t\t<ChildObjects/>\r\n\t\t\t</TabularSection>",
        ),
    ] {
        let original = std::fs::read_to_string(fixture.join(descriptor)).unwrap();
        let (before, tail) = original.split_once(&format!("  <{member} ")).unwrap();
        let (_, after) = tail.split_once(&format!("</{member}>")).unwrap();
        let sparse = format!("{before}{after}");
        let input = replace_fixture_source(
            input.tree(),
            &format!("src/{descriptor}"),
            sparse.as_bytes(),
        );
        let converted = edt_to_xml(&input, &options()).unwrap();
        let result = converted
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == target)
            .unwrap();
        assert!(
            std::str::from_utf8(result.bytes())
                .unwrap()
                .contains(ending),
            "{target}"
        );
    }
}

#[test]
fn edt_extension_adoption_preserves_absent_register_type_ids() {
    let root = extension_adoption_fixture();
    let source = read_xml_source(root.join("edt"), ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(root.join("edt").join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            concat!(
                "<informationRegisters>InformationRegister.ProbeSparseHistory</informationRegisters>",
                "</mdclass:Configuration>",
            ),
        );
    let input = replace_fixture_source(&source, config_path, config.as_bytes());
    let register = SourceEntry::from_bytes(
        SourcePath::new("src/InformationRegisters/ProbeSparseHistory/ProbeSparseHistory.mdo")
            .unwrap(),
        include_bytes!("fixtures/extension-adoption/sparse-register/ProbeSparseHistory.mdo")
            .to_vec(),
    )
    .unwrap();
    let tree = SourceTree::new(
        input
            .tree()
            .entries()
            .iter()
            .cloned()
            .chain([register])
            .collect(),
    )
    .unwrap();
    let result = edt_to_xml(&Project::from_tree(tree).unwrap(), &options()).unwrap();
    let register = result
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "InformationRegisters/ProbeSparseHistory.xml")
        .unwrap();
    let xml = std::str::from_utf8(register.bytes()).unwrap();
    assert!(xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    for uuid in [
        "b1000000-0000-4000-8000-0000000000e1",
        "b1000000-0000-4000-8000-0000000000e2",
    ] {
        assert!(xml.contains(&format!(
            "<ExtendedConfigurationObject>{uuid}</ExtendedConfigurationObject>"
        )));
    }
    assert!(xml.contains("<v8:Length>50</v8:Length>"));
    assert!(!xml.contains("<xr:GeneratedType"));
}

#[test]
fn edt_extension_adoption_rejects_inconsistent_compound_controls() {
    let input = compound_adoption_input();
    for (path, from, to, diagnostic) in [
        (
            "ExchangePlans/ProbeExchange/ProbeExchange.mdo",
            "xmlns:core=\"http://g5.1c.ru/v8/dt/mcore\"",
            "xmlns:core=\"urn:foreign\"",
            "unexpected core namespace on adopted ExchangePlan",
        ),
        (
            "AccumulationRegisters/ProbeTurns/ProbeTurns.mdo",
            "<registerType>Turnovers",
            "<registerType>FutureType",
            "unsupported adopted enum registerType",
        ),
        (
            "InformationRegisters/ProbeHistory/ProbeHistory.mdo",
            "b1000000-0000-4000-8000-000000000106",
            "b1000000-0000-4000-8000-000000000105",
            "duplicate adopted form identity",
        ),
        (
            "ExchangePlans/ProbeExchange/ProbeExchange.mdo",
            " thisNode=\"a1000000-0000-4000-8000-0000000019ff\"",
            "",
            "adopted exchange plan is missing thisNode",
        ),
        (
            "Catalogs/ProbeCatalog/ProbeCatalog.mdo",
            "<state>AdoptedCheck</state>",
            "<state>Unknown</state>",
            "unsupported predefined item state",
        ),
        (
            "DocumentJournals/ProbeJournal/Forms/InheritedList/Form.form",
            "<callType>After</callType>",
            "<callType>Before</callType>",
            "unsupported repeated adopted event",
        ),
        (
            "DocumentJournals/ProbeJournal/Forms/InheritedList/Form.form",
            "<name>ProbeAfter</name>",
            "<name/>",
            "adopted event handler name is empty",
        ),
        (
            "Documents/ProbeDocument/ProbeDocument.suppress",
            "fqn=\"Document.ProbeDocument\"",
            "fqn=\"Document.WrongDocument\"",
            "invalid EDT check suppression",
        ),
        (
            "Documents/ProbeDocument/ProbeDocument.suppress",
            "<suppress:SuppressGenericObject ",
            "<?unexpected value?>\n<suppress:SuppressGenericObject ",
            "invalid EDT check suppression",
        ),
    ] {
        let path = format!("src/{path}");
        let old = input
            .tree()
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == path)
            .unwrap();
        let old = std::str::from_utf8(old.bytes()).unwrap();
        assert!(old.contains(from));
        let changed = old.replace(from, to);
        let input = replace_fixture_source(input.tree(), &path, changed.as_bytes());
        let error = edt_to_xml(&input, &options()).err().unwrap();
        assert!(error.to_string().contains(diagnostic), "{error}");
    }
}

#[test]
fn edt_extension_adoption_retains_base_form_and_checked_types() {
    let fixture = extension_adoption_fixture();
    let project = fixture.join("edt");
    let source = read_xml_source(&project, ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(project.join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            concat!(
                "<commonForms>CommonForm.InheritedPanel</commonForms>",
                "<definedTypes>DefinedType.InheritedText</definedTypes>",
                "<definedTypes>DefinedType.InheritedNumber</definedTypes>",
                "<definedTypes>DefinedType.InheritedReference</definedTypes>",
                "<definedTypes>DefinedType.InheritedEmpty</definedTypes>",
                "</mdclass:Configuration>"
            ),
        );
    let updated = replace_fixture_source(&source, config_path, config.as_bytes());
    let form =
        read_xml_source(fixture.join("adopted-common-form"), ReaderLimits::default()).unwrap();
    let defined = read_xml_source(
        fixture.join("adopted-defined-type"),
        ReaderLimits::default(),
    )
    .unwrap();
    let added = form.entries().iter().chain(defined.entries()).map(|entry| {
        entry
            .with_path(SourcePath::new(format!("src/{}", entry.path())).unwrap())
            .unwrap()
    });
    let entries = updated.tree().entries().iter().cloned().chain(added);
    let input = Project::from_tree(SourceTree::new(entries.collect()).unwrap()).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();

    let memory = edt_to_xml(&input, &options()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    let base_path = "src/CommonForms/InheritedPanel/BaseForm/Form.form";
    assert!(
        memory
            .accounting
            .iter()
            .any(|entry| entry.path.as_str() == base_path
                && matches!(entry.disposition, ibcmd_edt::Disposition::Converted))
    );
    assert!(disk.accounting.iter().any(|entry| entry.path == base_path
        && matches!(entry.disposition, ibcmd_edt::Disposition::Converted)));
    let disk_tree = read_xml_source(disk.stage_root(), ReaderLimits::default()).unwrap();
    assert_adoption_fixture(&disk_tree, &memory.tree);

    let typed = std::fs::read(fixture.join("typed-common-event.form")).unwrap();
    let typed = replace_fixture_source(
        input.tree(),
        "src/CommonForms/InheritedPanel/Form.form",
        &typed,
    );
    let typed_memory = edt_to_xml(&typed, &options()).unwrap();
    assert_adoption_fixture(&typed_memory.tree, &memory.tree);

    let path = "CommonForms/InheritedPanel/Form.form";
    let legacy = std::fs::read_to_string(fixture.join("adopted-common-form").join(path)).unwrap();
    let marker_in_comment = legacy
        .replace("<form:Form ", "<!-- EventHandlerExtension -->\n<form:Form ")
        .replace("<event>OnCreateAtServer</event>", "<event>OnOpen</event>");
    let changed = replace_fixture_source(
        input.tree(),
        &format!("src/{path}"),
        marker_in_comment.as_bytes(),
    );
    let error = edt_to_xml(&changed, &options()).err().unwrap();
    assert!(
        error
            .to_string()
            .contains("unsupported event binding in adopted common form"),
        "{error}"
    );

    for (path, expected) in [
        (
            "Configuration.xml",
            &[
                "<DefinedType>InheritedText</DefinedType>",
                "<DefinedType>InheritedNumber</DefinedType>",
                "<CommandGroup>AdoptedGroup</CommandGroup>",
            ][..],
        ),
        (
            "CommonForms/InheritedPanel.xml",
            &[
                "<xr:Property>Form</xr:Property>",
                "<ObjectBelonging>Adopted</ObjectBelonging>",
                "<FormType>Managed</FormType>",
            ][..],
        ),
        (
            "CommonForms/InheritedPanel/Ext/Form.xml",
            &[
                "<HorizontalAlign>Right</HorizontalAlign>",
                r#"<BaseForm version="2.21">"#,
                "<HorizontalAlign>Center</HorizontalAlign>",
                "</BaseForm>",
            ][..],
        ),
        (
            "DefinedTypes/InheritedText.xml",
            &[
                "<v8:Type>xs:string</v8:Type>",
                "<v8:Length>24</v8:Length>",
                "<v8:AllowedLength>Variable</v8:AllowedLength>",
            ][..],
        ),
        (
            "DefinedTypes/InheritedNumber.xml",
            &[
                "<v8:Type>xs:decimal</v8:Type>",
                "<v8:Digits>7</v8:Digits>",
                "<v8:FractionDigits>2</v8:FractionDigits>",
            ][..],
        ),
        (
            "DefinedTypes/InheritedReference.xml",
            &["<v8:Type>cfg:CatalogRef.ProbeItems</v8:Type>"][..],
        ),
        ("DefinedTypes/InheritedEmpty.xml", &["<Type/>"][..]),
    ] {
        let file = memory
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == path)
            .unwrap();
        let xml = std::str::from_utf8(file.bytes()).unwrap();
        if path == "CommonForms/InheritedPanel/Ext/Form.xml" {
            let (body, base) = xml.split_once("<BaseForm ").unwrap();
            assert!(
                body.contains(
                    r#"<Event name="OnCreateAtServer" callType="Before">ProbeBefore</Event>"#
                ),
                "{xml}"
            );
            assert!(!base.contains("ProbeBefore"));
        }
        if path == "CommonForms/InheritedPanel.xml" {
            assert!(!xml.contains("UseStandardCommands"));
        }
        let mut remaining = xml;
        for text in expected {
            let (_, tail) = remaining
                .split_once(text)
                .unwrap_or_else(|| panic!("{path} is missing {text}: {xml}"));
            remaining = tail;
        }
    }
    let changed_paths = input.tree().entries().iter().map(|entry| {
        if entry.path().as_str() == base_path {
            entry
                .with_path(SourcePath::new(base_path.replace("/BaseForm/", "/baseform/")).unwrap())
                .unwrap()
        } else {
            entry.clone()
        }
    });
    let misnamed = Project::from_tree(SourceTree::new(changed_paths.collect()).unwrap()).unwrap();
    let bad_dir = temp.path().join("misnamed-base-form");
    publish_new_with_limits(misnamed.tree(), &bad_dir, ReaderLimits::default()).unwrap();
    for error in [
        edt_to_xml(&misnamed, &options()).unwrap_err(),
        read_directory_source(&bad_dir)
            .unwrap()
            .edt_to_xml(&options())
            .unwrap_err(),
    ] {
        assert!(
            error
                .to_string()
                .contains("missing exact adopted base form path"),
            "{error}"
        );
    }
    let type_path = "src/DefinedTypes/InheritedText/InheritedText.mdo";
    let definition = input
        .tree()
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == type_path)
        .unwrap();
    let bad_state =
        include_str!("fixtures/extension-adoption/invalid/DefinedTypeUnsupportedMemberState.xml");
    let changed = std::str::from_utf8(definition.bytes())
        .unwrap()
        .replace("<state>Checked</state>", bad_state.trim());
    let invalid = replace_fixture_source(input.tree(), type_path, changed.as_bytes());
    let error = edt_to_xml(&invalid, &options()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("unsupported DefinedType member state"),
        "{error}"
    );
}

fn chart_options() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

#[test]
fn owned_subsystem_command_interface_preserves_native_identity() {
    let project = extension_adoption_fixture().join("edt");
    let source = read_xml_source(&project, ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(project.join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            "<subsystems>Subsystem.Tools</subsystems></mdclass:Configuration>",
        );
    let config = replace_fixture_source(&source, config_path, config.as_bytes());
    let ns = r#" xmlns:mdclassExtension="http://g5.1c.ru/v8/dt/metadata/mdclass/extension""#;
    let control = r#"<extension xsi:type="mdclassExtension:SubsystemExtension"><commandInterface>Extended</commandInterface></extension>"#;
    let parent = "src/Subsystems/Tools/Tools.mdo";
    let nested = "src/Subsystems/Tools/Subsystems/Items/Items.mdo";
    let body = r#"<cmi:CommandInterface xmlns:cmi="http://g5.1c.ru/v8/dt/cmi">
    <commandsVisibility><visibilityFragments>
      <command>Catalog.Goods.StandardCommand.OpenList</command><visible><common>true</common></visible>
    </visibilityFragments></commandsVisibility></cmi:CommandInterface>"#;
    let build = |namespace: &str, state: &str| {
        let mut entries = config.tree().entries().to_vec();
        for (path, name, uuid, relation) in [
            (
                parent,
                "Tools",
                "24010000-0000-4000-8000-000000000001",
                "<subsystems>Items</subsystems>",
            ),
            (
                nested,
                "Items",
                "24010000-0000-4000-8000-000000000002",
                "<parentSubsystem>Subsystem.Tools</parentSubsystem>",
            ),
        ] {
            let text = format!(
                r#"<mdclass:Subsystem xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"{namespace} uuid="{uuid}">
                <name>{name}</name>{state}<includeInCommandInterface>true</includeInCommandInterface>{relation}
            </mdclass:Subsystem>"#
            );
            entries.push(
                SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.into_bytes()).unwrap(),
            );
        }
        entries.push(
            SourceEntry::from_bytes(
                SourcePath::new("src/Subsystems/Tools/Subsystems/Items/CommandInterface.cmi")
                    .unwrap(),
                body.as_bytes().to_vec(),
            )
            .unwrap(),
        );
        let p = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
        let manifest = "DT-INF/PROJECT.PMF";
        let pmf = std::fs::read_to_string(project.join(manifest))
            .unwrap()
            .replace("8.5.1", "8.3.27");
        replace_fixture_source(p.tree(), manifest, pmf.as_bytes())
    };
    let opts = ConversionOptions {
        edt_version: "2026.1".into(),
        ..chart_options()
    };
    let input = build(ns, control);
    let memory = edt_to_xml(&input, &opts).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&opts)
        .unwrap();
    let tree = read_xml_source(disk.stage_root(), ReaderLimits::default()).unwrap();
    assert_adoption_fixture(&tree, &memory.tree);
    for path in [
        "Subsystems/Tools.xml",
        "Subsystems/Tools/Subsystems/Items.xml",
        "Subsystems/Tools/Subsystems/Items/Ext/CommandInterface.xml",
    ] {
        let entry = tree
            .entries()
            .iter()
            .find(|e| e.path().as_str() == path)
            .unwrap_or_else(|| panic!("{path}"));
        let xml = std::str::from_utf8(entry.bytes()).unwrap();
        assert!(!xml.contains("Adopted"));
        if path.ends_with("CommandInterface.xml") {
            assert!(xml.contains("Catalog.Goods.StandardCommand.OpenList"));
        }
    }
    for decl in [ns, ""] {
        let plain = edt_to_xml(&build(decl, ""), &opts).unwrap();
        assert_adoption_fixture(&plain.tree, &tree);
    }
    let unknown = format!(r#"{ns} unsupportedProbe="true""#);
    let error = edt_to_xml(&build(&unknown, ""), &opts)
        .unwrap_err()
        .to_string();
    assert!(error.contains("unsupportedProbe"), "{error}");
    for bad in [
        control.replace("Extended", "Checked"),
        control.replace("SubsystemExtension", "CatalogExtension"),
        control.replace("</extension>", "<content>Extended</content></extension>"),
    ] {
        assert!(edt_to_xml(&build(ns, &bad), &opts).is_err());
    }
}

#[test]
fn edt_extension_adoption_retains_chart_manager_module() {
    use ibcmd_core::{artifact::ProfileId, diagnostic::ObjectPath};
    use ibcmd_xml::{MetadataRegistry, XmlReader, decode_source_metadata_envelope};

    const CONTROL: &str = "<managerModule>Extended</managerModule>";
    const MODULE: &str = "ChartsOfCharacteristicTypes/InheritedChart/Ext/ManagerModule.bsl";
    let options = chart_options();
    let profile = ProfileId::parse("xml-2.20").unwrap();
    for (control, body) in [
        (CONTROL, Some("// Probe\n")),
        ("", None),
        ("", Some("")),
        (CONTROL, None),
    ] {
        let input = adopted_chart_input(control, body);
        let memory = edt_to_xml(&input, &options).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let installed = temp.path().join("edt");
        let output = temp.path().join("xml");
        publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
        let disk = read_directory_source(&installed)
            .unwrap()
            .edt_to_xml(&options)
            .unwrap();
        disk.publish_new(&output).unwrap();
        let tree = read_xml_source(&output, ReaderLimits::default()).unwrap();
        assert_adoption_fixture(&tree, &memory.tree);

        let bytes =
            std::fs::read(output.join("ChartsOfCharacteristicTypes/InheritedChart.xml")).unwrap();
        let document = XmlReader::from_slice(&bytes).unwrap();
        let chart = decode_source_metadata_envelope(&document, profile.clone(), ObjectPath::root())
            .unwrap();
        assert_eq!(
            chart.root().identity().uuid().to_string(),
            "ee000000-0000-4000-8000-000000000101"
        );
        // Read back the sparse XML envelope independently of whole-project XML to EDT support.
        let returned = MetadataRegistry::default()
            .encode(&chart, &profile)
            .unwrap();
        assert_eq!(returned, bytes);
        let xml = std::str::from_utf8(&returned).unwrap();
        assert!(xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(xml.contains("<Name>InheritedChart</Name>"));
        assert!(xml.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000101</ExtendedConfigurationObject>"));
        let extended = usize::from(!control.is_empty() || body.is_some());
        assert_eq!(xml.matches("<xr:PropertyState>").count(), extended);
        assert_eq!(
            xml.matches("<xr:Property>ManagerModule</xr:Property>")
                .count(),
            extended
        );
        assert_eq!(
            xml.matches("<xr:State>Extended</xr:State>").count(),
            extended
        );

        let module = tree.entries().iter().find(|e| e.path().as_str() == MODULE);
        let owner = disk
            .canonical
            .objects()
            .iter()
            .find(|o| o.identity().uuid() == chart.root().identity().uuid())
            .unwrap();
        assert_eq!(owner.assets().len(), usize::from(body.is_some()));
        if let Some(text) = body {
            let module = module.unwrap();
            assert_eq!(module.bytes(), format!("\u{feff}{text}").as_bytes());
            assert_eq!(owner.assets()[0].sha256(), module.digest());
        } else {
            assert!(module.is_none());
        }
        for error in [
            xml_to_edt(&tree, &options).err().unwrap(),
            read_directory_source(&output)
                .unwrap()
                .xml_to_edt(&options)
                .err()
                .unwrap(),
        ] {
            assert!(
                error
                    .to_string()
                    .contains("XML to EDT extension conversion is unsupported"),
                "{error}"
            );
        }
    }
}

#[test]
fn edt_extension_adoption_rejects_invalid_chart_manager_module() {
    let options = chart_options();
    for control in [
        "<managerModule>Extended</managerModule><managerModule>Extended</managerModule>",
        "<managerModule>Checked</managerModule>",
        "<managerModule>Unknown</managerModule>",
    ] {
        let input = adopted_chart_input(control, Some("// Probe\n"));
        let temp = tempfile::tempdir().unwrap();
        let installed = temp.path().join("edt");
        let output = temp.path().join("xml");
        publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
        let disk = read_directory_source(&installed)
            .unwrap()
            .edt_to_xml(&options)
            .and_then(|result| result.publish_new(&output));
        for error in [
            edt_to_xml(&input, &options).err().unwrap(),
            disk.unwrap_err(),
        ] {
            assert!(
                error
                    .to_string()
                    .contains("invalid adopted descriptor state for managerModule"),
                "{error}"
            );
        }
        assert!(!output.exists());
    }
}

#[test]
fn edt_extension_adoption_accepts_binding_only_picture_and_catalog() {
    let fixture = extension_adoption_fixture();
    let project = fixture.join("edt");
    let source = read_xml_source(&project, ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(project.join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            concat!(
                "<commonPictures>CommonPicture.ProbeIcon</commonPictures>",
                "<catalogs>Catalog.ProbeCatalog</catalogs></mdclass:Configuration>"
            ),
        );
    let updated = replace_fixture_source(&source, config_path, config.as_bytes());
    let picture = r#"<mdclass:CommonPicture xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"
        uuid="e2000000-0000-4000-8000-000000000019" extendedConfigurationObject="b2000000-0000-4000-8000-000000000019">
        <name>ProbeIcon</name><objectBelonging>Adopted</objectBelonging>
    </mdclass:CommonPicture>"#;
    let catalog = include_str!(
        "fixtures/extension-adoption/adopted-compound/Catalogs/ProbeCatalog/ProbeCatalog.mdo"
    )
    .split_once("<extension ")
    .unwrap()
    .0
    .to_owned()
        + "<useStandardCommands>true</useStandardCommands></mdclass:Catalog>";
    let icon_path = "src/CommonPictures/ProbeIcon/ProbeIcon.mdo";
    let catalog_path = "src/Catalogs/ProbeCatalog/ProbeCatalog.mdo";
    let mut entries = updated.tree().entries().to_vec();
    for (path, text) in [(icon_path, picture), (catalog_path, catalog.as_str())] {
        entries.push(
            SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec())
                .unwrap(),
        );
    }
    let input = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
    let edt_2026 = ConversionOptions {
        edt_version: "2026.1".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    };
    let manifest = "DT-INF/PROJECT.PMF";
    let pmf = std::fs::read_to_string(project.join(manifest)).unwrap();
    for profile in [edt_2026, options()] {
        let pmf = pmf.replace("8.5.1", profile.runtime_version.as_deref().unwrap());
        let input = replace_fixture_source(input.tree(), manifest, pmf.as_bytes());
        let memory = edt_to_xml(&input, &profile).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let installed = temp.path().join("edt");
        publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
        let disk = read_directory_source(&installed)
            .unwrap()
            .edt_to_xml(&profile)
            .unwrap();
        let tree = read_xml_source(disk.stage_root(), ReaderLimits::default()).unwrap();
        assert_adoption_fixture(&tree, &memory.tree);
        for (path, own, base) in [
            (
                "CommonPictures/ProbeIcon.xml",
                "e2000000-0000-4000-8000-000000000019",
                "b2000000-0000-4000-8000-000000000019",
            ),
            (
                "Catalogs/ProbeCatalog.xml",
                "d1000000-0000-4000-8000-0000000000dc",
                "b1000000-0000-4000-8000-0000000000dc",
            ),
        ] {
            let entry = tree
                .entries()
                .iter()
                .find(|entry| entry.path().as_str() == path)
                .unwrap();
            let xml = std::str::from_utf8(entry.bytes()).unwrap();
            assert!(xml.contains(&format!(r#"uuid="{own}""#)));
            assert!(xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
            assert!(xml.contains(&format!(
                "<ExtendedConfigurationObject>{base}</ExtendedConfigurationObject>"
            )));
            assert!(!xml.contains("<xr:PropertyState>"));
            if path.starts_with("Catalogs/") {
                for suffix in 0..10 {
                    let id = format!("a1000000-0000-4000-8000-000000001b8{suffix}");
                    assert_eq!(xml.matches(&id).count(), 1, "{id}");
                }
            }
        }
        assert!(
            !tree
                .entries()
                .iter()
                .any(|e| e.path().as_str().starts_with("CommonPictures/ProbeIcon/"))
        );
    }
    for path in [
        "src/CommonPictures/ProbeIcon/Picture.png",
        "src/Catalogs/ProbeCatalog/ManagerModule.bsl",
    ] {
        let mut entries = input.tree().entries().to_vec();
        entries.push(SourceEntry::from_bytes(SourcePath::new(path).unwrap(), vec![]).unwrap());
        let invalid = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
        assert!(edt_to_xml(&invalid, &options()).is_err(), "{path}");
    }
    for (path, bad) in [
        (
            icon_path,
            picture.replace(
                "</mdclass:CommonPicture>",
                "<comment>Local label</comment></mdclass:CommonPicture>",
            ),
        ),
        (
            icon_path,
            picture.replace("extendedConfigurationObject=", "ignored="),
        ),
        (
            icon_path,
            picture.replace(
                "</mdclass:CommonPicture>",
                "<synonym/></mdclass:CommonPicture>",
            ),
        ),
        (
            catalog_path,
            catalog.replace("extendedConfigurationObject=", "ignored="),
        ),
        (
            catalog_path,
            catalog.replace("true</useStandardCommands>", "false</useStandardCommands>"),
        ),
        (
            catalog_path,
            catalog.replace(
                "</mdclass:Catalog>",
                "<codeLength>4</codeLength></mdclass:Catalog>",
            ),
        ),
    ] {
        let invalid = replace_fixture_source(input.tree(), path, bad.as_bytes());
        assert!(edt_to_xml(&invalid, &options()).is_err(), "{path}");
    }
}

#[test]
fn edt_extension_adoption_retains_descriptor_assets() {
    let fixture = extension_adoption_fixture();
    let project = fixture.join("edt");
    let source = read_xml_source(&project, ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(project.join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            concat!(
                "<chartsOfCharacteristicTypes>ChartOfCharacteristicTypes.InheritedChart</chartsOfCharacteristicTypes>",
                "<commonAttributes>CommonAttribute.InheritedAttribute</commonAttributes>",
                "<commonCommands>CommonCommand.InheritedAction</commonCommands>",
                "<commonCommands>CommonCommand.InheritedBuiltinAction</commonCommands>",
                "<constants>Constant.InheritedSwitch</constants>",
                "<constants>Constant.InheritedFormSetting</constants>",
                "<enums>Enum.ProbeEnum</enums>",
                "<eventSubscriptions>EventSubscription.NotifySubscription</eventSubscriptions>",
                "<reports>Report.InheritedBareReport</reports>",
                "<reports>Report.InheritedObjectReport</reports>",
                "<reports>Report.InheritedBothReport</reports>",
                "<roles>Role.InheritedRole</roles>",
                "<subsystems>Subsystem.InheritedArea</subsystems>",
                "<subsystems>Subsystem.UnboundArea</subsystems>",
                "</mdclass:Configuration>",
            ),
        );
    let updated = replace_fixture_source(&source, config_path, config.as_bytes());
    let assets = read_xml_source(
        fixture.join("adopted-descriptor-assets"),
        ReaderLimits::default(),
    )
    .unwrap();
    let mut entries = updated.tree().entries().to_vec();
    entries.extend(assets.entries().iter().map(|entry| {
        entry
            .with_path(SourcePath::new(format!("src/{}", entry.path())).unwrap())
            .unwrap()
    }));
    for (descriptor_path, contents) in [
        (
            "ProbeEnum.mdo",
            &include_bytes!("fixtures/extension-adoption/adopted-enum/ProbeEnum.mdo")[..],
        ),
        (
            "ManagerModule.bsl",
            &include_bytes!("fixtures/extension-adoption/adopted-enum/ManagerModule.bsl")[..],
        ),
    ] {
        let path = SourcePath::new(format!("src/Enums/ProbeEnum/{descriptor_path}")).unwrap();
        entries.push(SourceEntry::from_bytes(path, contents.to_vec()).unwrap());
    }
    let input = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
    let memory = edt_to_xml(&input, &options()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    let disk_tree = read_xml_source(disk.stage_root(), ReaderLimits::default()).unwrap();
    assert_adoption_fixture(&disk_tree, &memory.tree);
    let xml = |path| {
        let entry = memory
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == path)
            .unwrap();
        std::str::from_utf8(entry.bytes()).unwrap()
    };

    let area = xml("Subsystems/InheritedArea.xml");
    assert!(area.contains("<Subsystem>InheritedMenu</Subsystem>"));
    assert!(area.contains("<xr:Property>CommandInterface</xr:Property>"));
    assert!(area.contains("<Content/>"));
    let menu = xml("Subsystems/InheritedArea/Subsystems/InheritedMenu.xml");
    assert!(menu.contains("CommonCommand.InheritedAction"));
    assert!(!menu.contains("<IncludeInCommandInterface>"));
    assert!(!menu.contains("<xr:Property>Content</xr:Property>"));
    let unbound = xml("Subsystems/UnboundArea.xml");
    assert!(unbound.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(!unbound.contains("<ExtendedConfigurationObject>"));
    assert!(memory.accounting.iter().any(|entry| {
        entry.path.as_str() == "src/Subsystems/InheritedArea/CommandInterface.cmi"
            && matches!(entry.disposition, ibcmd_edt::Disposition::Converted)
    }));
    assert!(!memory.tree.entries().iter().any(|entry| {
        entry.path().as_str() == "Subsystems/InheritedArea/Ext/CommandInterface.xml"
    }));
    let interfaces = disk.empty_subsystem_command_interfaces();
    assert_eq!(interfaces.len(), 1);
    assert_eq!(
        interfaces["Subsystems/InheritedArea/CommandInterface.cmi"].to_string(),
        "ee000000-0000-4000-8000-00000000012c"
    );
    assert!(
        !interfaces
            .contains_key("Subsystems/InheritedArea/Subsystems/InheritedMenu/CommandInterface.cmi")
    );
    assert!(!interfaces.contains_key("Subsystems/UnboundArea/CommandInterface.cmi"));
    let chart = xml("ChartsOfCharacteristicTypes/InheritedChart.xml");
    assert!(chart.contains(r#"name="Characteristic.InheritedChart""#));
    assert!(chart.contains("<Type/>"));
    assert!(!chart.contains("<StandardAttributes>"));
    let attribute = xml("CommonAttributes/InheritedAttribute.xml");
    assert!(attribute.contains("<v8:Type>xs:string</v8:Type>"));
    assert!(attribute.contains("<v8:Length>25</v8:Length>"));
    assert!(!attribute.contains("<DataSeparation>"));
    let command = xml("CommonCommands/InheritedAction.xml");
    assert!(command.contains("<Group>CommandGroup.AdoptedGroup</Group>"));
    assert!(command.contains("<CommandParameterType/>"));
    assert!(command.contains("<xr:Property>CommandModule</xr:Property>"));
    let builtin = xml("CommonCommands/InheritedBuiltinAction.xml");
    assert!(builtin.contains("<Group>FormCommandBarImportant</Group>"));
    assert!(!builtin.contains("<xr:PropertyState>"));
    let constant = xml("Constants/InheritedSwitch.xml");
    assert!(constant.contains("<v8:Type>xs:boolean</v8:Type>"));
    assert!(
        constant
            .find("<xr:Property>ValueManagerModule</xr:Property>")
            .unwrap()
            < constant
                .find("<xr:Property>ManagerModule</xr:Property>")
                .unwrap()
    );
    assert!(!constant.contains("<UseStandardCommands>"));
    let setting = xml("Constants/InheritedFormSetting.xml");
    assert!(setting.contains("<v8:Type>v8:ValueStorage</v8:Type>"));
    assert!(setting.contains("<DefaultForm>CommonForm.InheritedPanel</DefaultForm>"));
    assert!(
        setting
            .find("<xr:Property>DefaultForm</xr:Property>")
            .unwrap()
            < setting
                .find("<xr:Property>ManagerModule</xr:Property>")
                .unwrap()
    );
    assert!(xml("Roles/InheritedRole.xml").contains("<xr:Property>Rights</xr:Property>"));
    assert!(xml("Roles/InheritedRole/Ext/Rights.xml").contains("<name>Administration</name>"));
    for name in [
        "role-rights-no-final-newline.rights",
        "role-rights-compact-object.rights",
        "role-rights-compact-document.rights",
    ] {
        let rights = std::fs::read(fixture.join(name)).unwrap();
        let rights_input = replace_fixture_source(
            input.tree(),
            "src/Roles/InheritedRole/Rights.rights",
            &rights,
        );
        let rights_output = edt_to_xml(&rights_input, &options()).unwrap();
        assert_adoption_fixture(&rights_output.tree, &memory.tree);
    }
    let rights = std::fs::read_to_string(fixture.join("role-rights-compact-document.rights"))
        .unwrap()
        .replace("Administration", "Admin\nistration");
    let malformed = replace_fixture_source(
        input.tree(),
        "src/Roles/InheritedRole/Rights.rights",
        rights.as_bytes(),
    );
    let error = edt_to_xml(&malformed, &options()).err().unwrap();
    assert!(error.to_string().contains("rights sidecar"), "{error}");
    assert!(!xml("Reports/InheritedBareReport.xml").contains("<xr:PropertyState>"));
    let report = xml("Reports/InheritedObjectReport.xml");
    assert!(report.contains("<xr:Property>ObjectModule</xr:Property>"));
    assert!(!report.contains("<xr:Property>ManagerModule</xr:Property>"));
    let report = xml("Reports/InheritedBothReport.xml");
    assert!(
        report
            .find("<xr:Property>ObjectModule</xr:Property>")
            .unwrap()
            < report
                .find("<xr:Property>ManagerModule</xr:Property>")
                .unwrap()
    );
    assert!(report.contains("dd000001-0000-4000-8000-00000000000c"));
    assert!(xml("Reports/InheritedBothReport/Ext/ObjectModule.bsl").contains("ProbeObjectModule"));
    assert!(
        xml("Reports/InheritedBothReport/Ext/ManagerModule.bsl").contains("ProbeManagerModule")
    );
    let subscription = xml("EventSubscriptions/NotifySubscription.xml");
    assert!(subscription.contains("<xr:Property>Source</xr:Property>"));
    assert!(subscription.contains("<xr:State>Notify</xr:State>"));
    assert!(!subscription.contains("<Source>"));
    assert!(!subscription.contains("<Handler>"));
    let enumeration = xml("Enums/ProbeEnum.xml");
    assert!(enumeration.contains("Test enumeration"));
    assert!(enumeration.contains("Deuxième choix"));
    assert!(enumeration.contains("b4400000-0000-4000-8000-00000000000b"));
    assert!(enumeration.contains("<xr:Property>ManagerModule</xr:Property>"));
    assert!(enumeration.contains("<Name>Other</Name>"));
    assert!(!enumeration.contains("<UseStandardCommands>"));
    assert!(
        memory
            .tree
            .entries()
            .iter()
            .any(|entry| entry.path().as_str() == "Enums/ProbeEnum/Ext/ManagerModule.bsl")
    );

    for (relative, before, after, diagnostic) in [
        (
            "Subsystems/InheritedArea/Subsystems/InheritedMenu/InheritedMenu.mdo",
            "CommonCommand.InheritedAction",
            "Report.",
            "invalid adopted subsystem content reference",
        ),
        (
            "Subsystems/InheritedArea/Subsystems/InheritedMenu/InheritedMenu.mdo",
            "CommonCommand.InheritedAction",
            "InvalidReference",
            "invalid adopted subsystem content reference",
        ),
        (
            "Constants/InheritedFormSetting/InheritedFormSetting.mdo",
            "CommonForm.InheritedPanel",
            "CommonForm.",
            "adopted constant default form and extension state disagree",
        ),
        (
            "Constants/InheritedFormSetting/InheritedFormSetting.mdo",
            "CommonForm.InheritedPanel",
            "CommonForm.A.B",
            "adopted constant default form and extension state disagree",
        ),
        (
            "CommonCommands/InheritedAction/InheritedAction.mdo",
            "CommandGroup.AdoptedGroup",
            "MissingGroup",
            "unsupported adopted common command group",
        ),
        (
            "CommonCommands/InheritedAction/InheritedAction.mdo",
            "CommandGroup.AdoptedGroup",
            "CommandGroup.A.B",
            "unsupported adopted common command group",
        ),
        (
            "Constants/InheritedFormSetting/InheritedFormSetting.mdo",
            "<defaultForm>Extended</defaultForm>",
            "",
            "adopted constant default form and extension state disagree",
        ),
        (
            "CommonCommands/InheritedAction/InheritedAction.mdo",
            "<commandParameterTypeExtension/>",
            "<commandParameterTypeExtension><types/></commandParameterTypeExtension>",
            "expected a plain language scalar",
        ),
        (
            "CommonAttributes/InheritedAttribute/InheritedAttribute.mdo",
            "<autoUse>DontUse</autoUse>",
            "<autoUse>Use</autoUse>",
            "unsupported adopted common attribute usage setting",
        ),
    ] {
        let bytes =
            std::fs::read_to_string(fixture.join("adopted-descriptor-assets").join(relative))
                .unwrap();
        assert!(bytes.contains(before));
        let changed = bytes.replace(before, after);
        let invalid =
            replace_fixture_source(input.tree(), &format!("src/{relative}"), changed.as_bytes());
        let error = edt_to_xml(&invalid, &options()).err().unwrap();
        assert!(error.to_string().contains(diagnostic), "{error}");
    }

    let cmi = "src/Subsystems/InheritedArea/CommandInterface.cmi";
    let invalid = replace_fixture_source(input.tree(), cmi,
        br#"<cmi:CommandInterface xmlns:cmi="http://g5.1c.ru/v8/dt/cmi"><groups/></cmi:CommandInterface>"#);
    let error = edt_to_xml(&invalid, &options()).err().unwrap();
    assert!(
        error
            .to_string()
            .contains("unsupported nonempty adopted subsystem command interface")
    );

    for (missing, property) in [
        ("src/Roles/InheritedRole/Rights.rights", "Rights"),
        ("src/Enums/ProbeEnum/ManagerModule.bsl", "ManagerModule"),
    ] {
        let entries = input
            .tree()
            .entries()
            .iter()
            .filter(|entry| entry.path().as_str() != missing)
            .cloned()
            .collect();
        let invalid = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
        let error = edt_to_xml(&invalid, &options()).err().unwrap();
        assert!(
            error
                .to_string()
                .contains(&format!("adopted {property} state and sidecar disagree")),
            "{error}"
        );
    }
}

#[test]
fn edt_extension_adoption_retains_common_attribute_content() {
    let project = extension_adoption_fixture().join("edt");
    let source = read_xml_source(&project, ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(project.join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            "<commonAttributes>CommonAttribute.Region</commonAttributes></mdclass:Configuration>",
        );
    let updated = replace_fixture_source(&source, config_path, config.as_bytes());
    let path = "src/CommonAttributes/Region/Region.mdo";
    let descriptor = r#"<mdclass:CommonAttribute xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
  xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass"
  xmlns:mdclassExtension="http://g5.1c.ru/v8/dt/metadata/mdclass/extension"
  uuid="ee000000-0000-4000-8000-000000000011"
  extendedConfigurationObject="bb000000-0000-4000-8000-000000000011">
  <name>Region</name>
  <objectBelonging>Adopted</objectBelonging>
  <extension xsi:type="mdclassExtension:CommonAttributeExtension">
    <extendedConfigurationObject>Checked</extendedConfigurationObject>
    <typeExtension>
      <types><state>Checked</state><type>Number</type></types>
      <numberQualifiers><precision>7</precision><nonNegative>true</nonNegative></numberQualifiers>
    </typeExtension>
    <content>Extended</content>
  </extension>
  <content><metadata>InformationRegister.Prices</metadata><use>Use</use></content>
  <content><metadata>Catalog.Goods</metadata><use>DontUse</use></content>
</mdclass:CommonAttribute>"#;
    let mut entries = updated.tree().entries().to_vec();
    entries.push(
        SourceEntry::from_bytes(
            SourcePath::new(path).unwrap(),
            descriptor.as_bytes().to_vec(),
        )
        .unwrap(),
    );
    let input = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
    let edt_2026 = ConversionOptions {
        edt_version: "2026.1".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    };
    for profile in [edt_2026, options()] {
        let manifest = "DT-INF/PROJECT.PMF";
        let pmf = std::fs::read_to_string(project.join(manifest))
            .unwrap()
            .replace("8.5.1", profile.runtime_version.as_deref().unwrap());
        let input = replace_fixture_source(input.tree(), manifest, pmf.as_bytes());
        let temp = tempfile::tempdir().unwrap();
        let installed = temp.path().join("edt");
        publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();

        let memory = edt_to_xml(&input, &profile).unwrap();
        let directory = read_directory_source(&installed)
            .unwrap()
            .edt_to_xml(&profile)
            .unwrap();
        let disk = read_xml_source(directory.stage_root(), ReaderLimits::default()).unwrap();
        assert_adoption_fixture(&disk, &memory.tree);
        let entry = memory
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == "CommonAttributes/Region.xml")
            .unwrap();
        let xml = std::str::from_utf8(entry.bytes()).unwrap();
        assert!(
            xml.contains(r#"<CommonAttribute uuid="ee000000-0000-4000-8000-000000000011">"#),
            "{xml}"
        );
        assert!(xml.contains("<xr:Property>Content</xr:Property>"), "{xml}");
        assert!(xml.contains("<xr:State>Extended</xr:State>"));
        assert!(xml.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000011</ExtendedConfigurationObject>"));
        assert!(xml.contains("<v8:Type>xs:decimal</v8:Type>"));
        assert!(xml.contains("<v8:Digits>7</v8:Digits>"), "{xml}");
        assert!(
            xml.contains("<v8:AllowedSign>Nonnegative</v8:AllowedSign>"),
            "{xml}"
        );
        let content = xml
            .split_once("<Content>")
            .unwrap()
            .1
            .split_once("</Content>")
            .unwrap()
            .0;
        assert_eq!(
            content.split_whitespace().collect::<String>(),
            concat!(
                "<xr:Item><xr:Metadata>InformationRegister.Prices</xr:Metadata><xr:Use>Use</xr:Use><xr:ConditionalSeparation/></xr:Item>",
                "<xr:Item><xr:Metadata>Catalog.Goods</xr:Metadata><xr:Use>DontUse</xr:Use><xr:ConditionalSeparation/></xr:Item>"
            )
        );
    }
    for invalid in [
        descriptor.replace("InformationRegister.Prices", "Catalog.Goods"),
        descriptor.replace("InformationRegister.Prices", ""),
        descriptor.replace("<metadata>", r#"<metadata xmlns="urn:other">"#),
        descriptor.replace("<use>Use</use>", "<use>Use</use><extra/>"),
        descriptor.replace(
            "<content>Extended</content>",
            "<content>Extended</content><content>Extended</content>",
        ),
        format!(
            "{}</mdclass:CommonAttribute>",
            descriptor.split_once("<content><metadata>").unwrap().0
        ),
        descriptor.replace("<use>Use</use>", ""),
        descriptor.replace("<use>Use</use>", "<use>Unknown</use>"),
        descriptor.replace("<content>Extended</content>", ""),
        descriptor.replace("<content>Extended</content>", "<content>Checked</content>"),
    ] {
        let invalid = replace_fixture_source(input.tree(), path, invalid.as_bytes());
        assert!(edt_to_xml(&invalid, &options()).is_err());
    }
}

#[test]
fn edt_extension_adoption_retains_functional_option_controls() {
    let fixture = extension_adoption_fixture();
    let project = fixture.join("edt");
    let source = read_xml_source(&project, ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(project.join(config_path))
        .unwrap()
        .replace(
            "</mdclass:Configuration>",
            concat!(
                "<functionalOptions>FunctionalOption.CheckedOption</functionalOptions>",
                "<functionalOptions>FunctionalOption.ExtendedOption</functionalOptions>",
                "</mdclass:Configuration>"
            ),
        );
    let updated = replace_fixture_source(&source, config_path, config.as_bytes());
    let mut entries = updated.tree().entries().to_vec();
    let mut expected = Vec::new();
    for name in ["CheckedOption", "ExtendedOption"] {
        let input = std::fs::read(fixture.join(format!("functional-options/{name}.mdo"))).unwrap();
        let path = SourcePath::new(format!("src/FunctionalOptions/{name}/{name}.mdo")).unwrap();
        entries.push(SourceEntry::from_bytes(path, input).unwrap());
        let output = std::fs::read(fixture.join(format!("functional-options/{name}.xml"))).unwrap();
        let path = SourcePath::new(format!("FunctionalOptions/{name}.xml")).unwrap();
        expected.push(SourceEntry::from_bytes(path, output).unwrap());
    }
    let expected = SourceTree::new(expected).unwrap();
    let input = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
    let directory = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    for tree in [
        edt_to_xml(&input, &options()).unwrap().tree,
        read_xml_source(directory.stage_root(), ReaderLimits::default()).unwrap(),
    ] {
        let selected = tree
            .entries()
            .iter()
            .filter(|entry| entry.path().as_str().starts_with("FunctionalOptions/"))
            .cloned()
            .collect();
        assert_adoption_fixture(&SourceTree::new(selected).unwrap(), &expected);
    }
    let extended =
        include_str!("fixtures/extension-adoption/functional-options/ExtendedOption.mdo");
    let empty =
        include_str!("fixtures/extension-adoption/functional-options/empty-content.edt.xml");
    let invalid = extended.replace("<content>DataProcessor.ProbeClient</content>", empty.trim());
    let path = "src/FunctionalOptions/ExtendedOption/ExtendedOption.mdo";
    let invalid = replace_fixture_source(input.tree(), path, invalid.as_bytes());
    let invalid_dir = temp.path().join("invalid");
    publish_new_with_limits(invalid.tree(), &invalid_dir, ReaderLimits::default()).unwrap();
    for error in [
        edt_to_xml(&invalid, &options()).unwrap_err(),
        read_directory_source(&invalid_dir)
            .unwrap()
            .edt_to_xml(&options())
            .unwrap_err(),
    ] {
        assert!(
            error
                .to_string()
                .contains("invalid adopted functional option content reference"),
            "{error}"
        );
    }
}

#[test]
fn edt_extension_adoption_retains_populated_default_roles() {
    let fixture = extension_adoption_fixture();
    let source = read_xml_source(fixture.join("edt"), ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(fixture.join("edt").join(config_path)).unwrap();
    let roles = include_str!("fixtures/extension-adoption/root-controls/default-roles.edt.xml");
    let config = config.replace(
        "</mdclass:Configuration>",
        &format!("{roles}</mdclass:Configuration>"),
    );
    let input = replace_fixture_source(&source, config_path, config.as_bytes());
    let result = edt_to_xml(&input, &options()).unwrap().tree;
    let rendered = result
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "Configuration.xml")
        .unwrap();
    let rendered = std::str::from_utf8(rendered.bytes()).unwrap();
    let (_, rest) = rendered.split_once("<DefaultRoles>").unwrap();
    let (items, _) = rest.split_once("</DefaultRoles>").unwrap();
    let actual: Vec<_> = items
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let expected: Vec<_> =
        include_str!("fixtures/extension-adoption/root-controls/default-roles.designer.xml")
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("<xr:Item "))
            .collect();
    assert_eq!(actual, expected);
}

#[test]
fn explicit_unset_language_binding_matches_the_designer_oracle() {
    let fixture = extension_adoption_fixture();
    let source = read_xml_source(fixture.join("edt"), ReaderLimits::default()).unwrap();
    let path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(fixture.join("edt").join(path)).unwrap();
    let (before, english) = config.split_once("<name>English</name>").unwrap();
    let english = english.replacen(
        "<languageCode>Checked</languageCode>",
        "<extendedConfigurationObject>None</extendedConfigurationObject><languageCode>Checked</languageCode>",
        1,
    );
    let config = format!("{before}<name>English</name>{english}");
    let project = replace_fixture_source(&source, path, config.as_bytes());
    let expected = read_xml_source(fixture.join("designer"), ReaderLimits::default()).unwrap();
    assert_adoption_fixture(&edt_to_xml(&project, &options()).unwrap().tree, &expected);
}

#[test]
fn edt_extension_adoption_matches_designer_fixture_in_both_routes() {
    let fixture = extension_adoption_fixture();
    let project = fixture.join("edt");
    let input =
        Project::from_tree(read_xml_source(&project, ReaderLimits::default()).unwrap()).unwrap();
    assert!(edt_project_intent(input.tree()).unwrap().extension);
    let expected = read_xml_source(fixture.join("designer"), ReaderLimits::default()).unwrap();
    let memory = edt_to_xml(&input, &options()).unwrap().tree;
    assert_adoption_fixture(&memory, &expected);

    let directory = read_directory_source(&project)
        .unwrap()
        .edt_to_xml(&options())
        .unwrap();
    assert_adoption_fixture(
        &read_xml_source(directory.stage_root(), ReaderLimits::default()).unwrap(),
        &expected,
    );
    for path in [
        "README.md",
        "docs/guide.md",
        ".settings/com.e1c.langtool.v8.dt.prefs",
        ".settings/com.e1c.v8codestyle.autosort.prefs",
        ".settings/com.e1c.v8codestyle.bsl.prefs",
        ".settings/com.e1c.v8codestyle.prefs",
    ] {
        assert!(
            directory.accounting.iter().any(|entry| entry.path == path),
            "{path}"
        );
    }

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

    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(input.tree(), &installed, ReaderLimits::default()).unwrap();
    let controls = installed.join(".project");
    let generic = std::fs::read_to_string(&controls)
        .unwrap()
        .replace("V8ExtensionNature", "V8ConfigurationNature");
    std::fs::write(controls, generic).unwrap();
    let input =
        Project::from_tree(read_xml_source(&installed, ReaderLimits::default()).unwrap()).unwrap();
    assert_adoption_fixture(&edt_to_xml(&input, &options()).unwrap().tree, &expected);
    assert!(
        read_directory_source(&installed)
            .unwrap()
            .edt_to_xml(&options())
            .is_ok()
    );
}

#[test]
fn adopted_common_module_preserves_multilingual_synonyms() {
    let fixture = extension_adoption_fixture().join("edt");
    let source = read_xml_source(&fixture, ReaderLimits::default()).unwrap();
    let path = "src/CommonModules/ProbeModule/ProbeModule.mdo";
    let module = std::fs::read_to_string(fixture.join(path))
        .unwrap()
        .replace(
            "<objectBelonging>Adopted</objectBelonging>",
            concat!(
                "<synonym><key>en</key><value>Example module</value></synonym>",
                "<synonym><key>ro</key><value>Modul exemplu</value></synonym>",
                "<synonym><key>ru</key><value>Пример модуля</value></synonym>",
                "<objectBelonging>Adopted</objectBelonging>",
            ),
        )
        .replace(
            "<module>Extended</module>",
            "<module>Extended</module><synonym>Extended</synonym>",
        );
    let project = replace_fixture_source(&source, path, module.as_bytes());
    let converted = edt_to_xml(&project, &options()).unwrap();
    let output = converted
        .tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == "CommonModules/ProbeModule.xml")
        .unwrap();
    let output = std::str::from_utf8(output.bytes()).unwrap();
    for (code, text) in [
        ("en", "Example module"),
        ("ro", "Modul exemplu"),
        ("ru", "Пример модуля"),
    ] {
        assert!(
            output.contains(&format!("<v8:lang>{code}</v8:lang>")),
            "{output}"
        );
        assert!(
            output.contains(&format!("<v8:content>{text}</v8:content>")),
            "{output}"
        );
    }
}

fn adoption_project_for(opts: &ConversionOptions) -> Project {
    let fixture = extension_adoption_fixture().join("edt");
    let source = read_xml_source(&fixture, ReaderLimits::default()).unwrap();
    let mut project = Project::from_tree(source).unwrap();
    for input in ["DT-INF/PROJECT.PMF", "src/Configuration/Configuration.mdo"] {
        let text = std::fs::read_to_string(fixture.join(input))
            .unwrap()
            .replace("8.5.1", opts.runtime_version.as_deref().unwrap());
        project = replace_fixture_source(project.tree(), input, text.as_bytes());
    }
    project
}

fn convert_adoption_both_routes(project: &Project, opts: &ConversionOptions) -> SourceTree {
    let actual = edt_to_xml(project, opts).unwrap().tree;
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt");
    publish_new_with_limits(project.tree(), &installed, ReaderLimits::default()).unwrap();
    let directory = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(opts)
        .unwrap();
    assert_adoption_fixture(
        &read_xml_source(directory.stage_root(), ReaderLimits::default()).unwrap(),
        &actual,
    );
    actual
}

#[test]
fn adopted_module_distinguishes_missing_and_explicit_client_flags() {
    const PATH: &str = "src/CommonModules/ImplicitModule/ImplicitModule.mdo";
    for opts in [
        ConversionOptions {
            edt_version: "2025.2".into(),
            ..chart_options()
        },
        options(),
    ] {
        let input = adoption_project_for(&opts);
        let descriptor =
            std::fs::read_to_string(extension_adoption_fixture().join("edt").join(PATH)).unwrap();
        let checked = descriptor.replace(
            "</extension>",
            "<clientOrdinaryApplication>Checked</clientOrdinaryApplication></extension>",
        );
        for (explicit, expected) in [
            (None, None),
            (None, Some("false")),
            (Some("false"), Some("false")),
            (Some("true"), Some("true")),
        ] {
            let text = match explicit {
                None if expected.is_none() => descriptor.clone(),
                None => checked.clone(),
                Some(flag) => checked.replace(
                    "</mdclass:CommonModule>",
                    &format!("<clientOrdinaryApplication>{flag}</clientOrdinaryApplication></mdclass:CommonModule>"),
                ),
            };
            let project = replace_fixture_source(input.tree(), PATH, text.as_bytes());
            let xml = convert_adoption_both_routes(&project, &opts);
            let module = |path: &str| {
                let entry = xml
                    .entries()
                    .iter()
                    .find(|e| e.path().as_str() == path)
                    .unwrap();
                std::str::from_utf8(entry.bytes()).unwrap()
            };
            let adopted = module("CommonModules/ImplicitModule.xml");
            assert!(adopted.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
            assert!(adopted.contains("<ExtendedConfigurationObject>66666666-6666-4666-8666-666666666666</ExtendedConfigurationObject>"));
            assert_eq!(
                adopted.matches("<ClientOrdinaryApplication").count(),
                usize::from(expected.is_some())
            );
            if let Some(flag) = expected {
                assert!(adopted.contains(&format!(
                    "<ClientOrdinaryApplication>{flag}</ClientOrdinaryApplication>"
                )));
            }
            let own = module("CommonModules/SparseModule.xml");
            assert!(own.contains("<ClientOrdinaryApplication>false</ClientOrdinaryApplication>"));
            assert!(!own.contains("<ExtendedConfigurationObject"));
        }
    }
}

#[test]
fn adopted_picture_keeps_the_extension_state_and_the_exact_image() {
    let opts = chart_options();
    let input = adoption_project_for(&opts);
    let path = "src/CommonPictures/AdoptedPicture/AdoptedPicture.mdo";
    let descriptor = include_str!(
        "fixtures/extension-adoption/edt/src/CommonPictures/AdoptedPicture/AdoptedPicture.mdo"
    );
    let image = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#;
    let with_picture = |state: &str, extension: &str| {
        let text = descriptor.replace(
            "</extension>",
            &format!("<picture>{state}</picture></extension>"),
        );
        let mut entries = replace_fixture_source(input.tree(), path, text.as_bytes())
            .tree()
            .entries()
            .to_vec();
        entries.push(
            SourceEntry::from_bytes(
                SourcePath::new(format!(
                    "src/CommonPictures/AdoptedPicture/Picture.{extension}"
                ))
                .unwrap(),
                image.to_vec(),
            )
            .unwrap(),
        );
        Project::from_tree(SourceTree::new(entries).unwrap()).unwrap()
    };
    let project = with_picture("Extended", "svg");
    let actual = convert_adoption_both_routes(&project, &opts);
    let file = |path: &str| {
        actual
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == path)
            .unwrap()
            .bytes()
    };
    let xml = std::str::from_utf8(file("CommonPictures/AdoptedPicture.xml")).unwrap();
    assert!(xml.contains("<xr:Property>Picture</xr:Property>"));
    assert!(xml.contains("<xr:State>Extended</xr:State>"));
    assert!(xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(
        std::str::from_utf8(file("CommonPictures/AdoptedPicture/Ext/Picture.xml"))
            .unwrap()
            .contains("<xr:Abs>Picture.svg</xr:Abs>")
    );
    assert_eq!(
        file("CommonPictures/AdoptedPicture/Ext/Picture/Picture.svg"),
        image
    );
    let undeclared = replace_fixture_source(project.tree(), path, descriptor.as_bytes());
    let mut ambiguous = project.tree().entries().to_vec();
    ambiguous.push(
        SourceEntry::from_bytes(
            SourcePath::new("src/CommonPictures/AdoptedPicture/Picture.png").unwrap(),
            vec![0],
        )
        .unwrap(),
    );
    let ambiguous = Project::from_tree(SourceTree::new(ambiguous).unwrap()).unwrap();
    for (invalid, message) in [
        (undeclared, "state and sidecar disagree"),
        (ambiguous, "unsupported adopted picture body"),
        (
            with_picture("Extended", "a&b"),
            "unsupported adopted picture body",
        ),
        (
            with_picture("Unknown", "svg"),
            "invalid adopted descriptor state for picture",
        ),
    ] {
        let err = edt_to_xml(&invalid, &opts).unwrap_err();
        assert!(err.to_string().contains(message), "{err}");
    }
}

#[test]
fn adopted_command_group_uses_the_edt_category_default_only_when_omitted() {
    let fixture = extension_adoption_fixture().join("edt");
    let path = "src/CommandGroups/AdoptedGroup/AdoptedGroup.mdo";
    let descriptor = std::fs::read_to_string(fixture.join(path)).unwrap();
    let category = "<category>FormCommandBar</category>";
    for opts in [chart_options(), options()] {
        let project = adoption_project_for(&opts);
        let omitted = replace_fixture_source(
            project.tree(),
            path,
            descriptor.replace(category, "").as_bytes(),
        );
        let explicit = replace_fixture_source(
            project.tree(),
            path,
            descriptor
                .replace(category, "<category>NavigationPanel</category>")
                .as_bytes(),
        );
        let expected = edt_to_xml(&explicit, &opts).unwrap().tree;
        let actual = convert_adoption_both_routes(&omitted, &opts);
        let group = actual
            .entries()
            .iter()
            .find(|e| e.path().as_str() == "CommandGroups/AdoptedGroup.xml")
            .unwrap();
        let xml = std::str::from_utf8(group.bytes()).unwrap();
        assert!(
            xml.contains("<Category>NavigationPanel</Category>"),
            "{xml}"
        );
        assert!(xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert_adoption_fixture(&actual, &expected);
    }
}

#[test]
fn edt_extension_adoption_rejects_contradictory_fixture_controls() {
    let fixture = extension_adoption_fixture();
    let source = read_xml_source(fixture.join("edt"), ReaderLimits::default()).unwrap();
    let config_path = "src/Configuration/Configuration.mdo";
    let config = std::fs::read_to_string(fixture.join("edt").join(config_path)).unwrap();
    let language_start = config
        .find(r#"<languages uuid="44444444-4444-4444-8444-444444444444">"#)
        .unwrap();
    let language_end = language_start
        + config[language_start..].find("</languages>").unwrap()
        + "</languages>".len();
    let checked_missing_binding =
        std::fs::read_to_string(fixture.join("invalid/LanguageWithCheckedMissingBinding.xml"))
            .unwrap();
    // #1185: adopted language without base UUID attribute but with Checked flag
    // converts cleanly and matches the unbound adopted Designer XML.
    let valid_unbound_checked_config = format!(
        "{}{}{}",
        &config[..language_start],
        checked_missing_binding.trim_end(),
        &config[language_end..]
    );
    let converted_unbound = edt_to_xml(
        &replace_fixture_source(
            &source,
            config_path,
            valid_unbound_checked_config.as_bytes(),
        ),
        &options(),
    )
    .unwrap();
    let english_xml = std::str::from_utf8(
        converted_unbound
            .tree
            .entries()
            .iter()
            .find(|entry| entry.path().as_str() == "Languages/English.xml")
            .unwrap()
            .bytes(),
    )
    .unwrap();
    assert!(english_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(!english_xml.contains("<ExtendedConfigurationObject>"));

    // Base UUID attribute paired with <extendedConfigurationObject>None</extendedConfigurationObject>
    // remains contradictory and must be rejected.
    let invalid_language = checked_missing_binding
        .replace(
            r#"<languages uuid="44444444-4444-4444-8444-444444444444">"#,
            r#"<languages uuid="44444444-4444-4444-8444-444444444444" extendedConfigurationObject="55555555-5555-4555-8555-555555555555">"#,
        )
        .replace(
            "<extendedConfigurationObject>Checked</extendedConfigurationObject>",
            "<extendedConfigurationObject>None</extendedConfigurationObject>",
        );
    let invalid_config = format!(
        "{}{}{}",
        &config[..language_start],
        invalid_language.trim_end(),
        &config[language_end..]
    );
    let invalid_module =
        std::fs::read(fixture.join("invalid/ModuleWithExtendedServer.mdo")).unwrap();
    let invalid_root = std::fs::read_to_string(
        fixture.join("invalid/ConfigurationWithExtendedDefaultLanguage.xml"),
    )
    .unwrap();
    let unknown_root = include_str!(
        "fixtures/extension-adoption/invalid/ConfigurationWithUnknownCheckedProperty.xml"
    );
    let missing_category =
        include_bytes!("fixtures/extension-adoption/invalid/CommandGroupWithoutCategory.mdo");
    let invalid_category =
        include_str!("fixtures/extension-adoption/invalid/CommandGroupWithUnknownCategory.xml");
    let invalid_category = std::str::from_utf8(missing_category).unwrap().replace(
        "</mdclass:CommandGroup>",
        &format!("{invalid_category}</mdclass:CommandGroup>"),
    );

    for (path, replacement, diagnostic) in [
        (
            "src/CommandGroups/AdoptedGroup/AdoptedGroup.mdo",
            std::str::from_utf8(missing_category)
                .unwrap()
                .replace(
                    "</mdclass:CommandGroup>",
                    "<category/></mdclass:CommandGroup>",
                )
                .into_bytes(),
            "adopted command group has no category value",
        ),
        (
            "src/CommandGroups/AdoptedGroup/AdoptedGroup.mdo",
            invalid_category.into_bytes(),
            "unsupported adopted command group category UnknownFixtureCategory",
        ),
        (
            "src/CommonModules/ProbeModule/ProbeModule.mdo",
            invalid_module,
            "unsupported CommonModuleExtension value server",
        ),
        (
            config_path,
            invalid_config.into_bytes(),
            "unsupported EDT LanguageExtension flags",
        ),
        (
            config_path,
            config
                .replace(
                    "<defaultLanguage>Checked</defaultLanguage>",
                    invalid_root.trim_end(),
                )
                .into_bytes(),
            "unsupported ConfigurationExtension state for defaultLanguage",
        ),
        (
            config_path,
            config
                .replace(
                    "<defaultLanguage>Checked</defaultLanguage>",
                    unknown_root.trim_end(),
                )
                .into_bytes(),
            "unsupported ConfigurationExtension state for unknownProperty",
        ),
    ] {
        let project = replace_fixture_source(&source, path, &replacement);
        let temp = tempfile::tempdir().unwrap();
        let installed = temp.path().join("edt");
        publish_new_with_limits(project.tree(), &installed, ReaderLimits::default()).unwrap();
        for error in [
            edt_to_xml(&project, &options()).unwrap_err(),
            read_directory_source(&installed)
                .unwrap()
                .edt_to_xml(&options())
                .unwrap_err(),
        ] {
            assert!(error.to_string().contains(diagnostic), "{error}");
        }
    }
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

#[test]
fn edt_extension_adoption_handles_checked_cct_report_templates_and_chart_of_accounts() {
    let root = include_str!("fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = root.split_once("<styleItems>").unwrap();
    let configuration = header.replace("8.5.1", "8.3.27")
        + concat!(
            "<chartsOfCharacteristicTypes>ChartOfCharacteristicTypes.CheckedChart</chartsOfCharacteristicTypes>",
            "<chartsOfAccounts>ChartOfAccounts.InheritedAccounts</chartsOfAccounts>",
            "<reports>Report.TemplateReport</reports>",
            "</mdclass:Configuration>",
        );
    let checked_chart = include_str!(
        "fixtures/extension-adoption/repro-adopted-cases/ChartsOfCharacteristicTypes/CheckedChart/CheckedChart.mdo"
    );
    let template_report = include_str!(
        "fixtures/extension-adoption/repro-adopted-cases/Reports/TemplateReport/TemplateReport.mdo"
    );
    let template_txt = include_str!(
        "fixtures/extension-adoption/repro-adopted-cases/Reports/TemplateReport/Templates/ExtendedTextTpl/Template.txt"
    );
    let inherited_accounts = include_str!(
        "fixtures/extension-adoption/repro-adopted-cases/ChartsOfAccounts/InheritedAccounts/InheritedAccounts.mdo"
    );

    let files = [
        (
            ".project",
            include_str!("fixtures/extension-adoption/edt/.project"),
        ),
        (
            "DT-INF/PROJECT.PMF",
            "Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n",
        ),
        (
            "src/Configuration/Configuration.mdo",
            configuration.as_str(),
        ),
        (
            "src/ChartsOfCharacteristicTypes/CheckedChart/CheckedChart.mdo",
            checked_chart,
        ),
        (
            "src/Reports/TemplateReport/TemplateReport.mdo",
            template_report,
        ),
        (
            "src/Reports/TemplateReport/Templates/ExtendedTextTpl/Template.txt",
            template_txt,
        ),
        (
            "src/ChartsOfAccounts/InheritedAccounts/InheritedAccounts.mdo",
            inherited_accounts,
        ),
    ];
    let entries = files
        .into_iter()
        .map(|(path, text)| {
            SourceEntry::from_bytes(SourcePath::new(path).unwrap(), text.as_bytes().to_vec())
                .unwrap()
        })
        .collect();
    let project = Project::from_tree(SourceTree::new(entries).unwrap()).unwrap();
    let converted = edt_to_xml(&project, &chart_options()).unwrap();
    let xml = |path: &str| {
        std::str::from_utf8(
            converted
                .tree
                .entries()
                .iter()
                .find(|entry| entry.path().as_str() == path)
                .unwrap_or_else(|| panic!("missing output {path}"))
                .bytes(),
        )
        .unwrap()
        .to_owned()
    };

    // c10b (#1215): Adopted ChartOfCharacteristicTypes with checked code/description/predefined.
    let cct = xml("ChartsOfCharacteristicTypes/CheckedChart.xml");
    assert!(
        cct.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{cct}"
    );
    assert!(
        cct.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000201</ExtendedConfigurationObject>"),
        "{cct}"
    );
    assert!(cct.contains("<CodeLength>9</CodeLength>"), "{cct}");
    assert!(
        cct.contains("<CodeAllowedLength>Variable</CodeAllowedLength>"),
        "{cct}"
    );
    assert!(
        cct.contains("<DescriptionLength>25</DescriptionLength>"),
        "{cct}"
    );
    let cct_predef = xml("ChartsOfCharacteristicTypes/CheckedChart/Ext/Predefined.xml");
    assert!(
        cct_predef.contains("<ExtensionState>AdoptedCheck</ExtensionState>"),
        "{cct_predef}"
    );

    // c10c (#1217): Adopted Report with extended and bare adopted Templates.
    let rep = xml("Reports/TemplateReport.xml");
    assert!(
        rep.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{rep}"
    );
    assert!(
        rep.contains("<Template>ExtendedTextTpl</Template>"),
        "{rep}"
    );
    assert!(rep.contains("<Template>BareAdoptedTpl</Template>"), "{rep}");
    let ext_tpl = xml("Reports/TemplateReport/Templates/ExtendedTextTpl.xml");
    assert!(
        ext_tpl.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{ext_tpl}"
    );
    assert!(
        ext_tpl.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000203</ExtendedConfigurationObject>"),
        "{ext_tpl}"
    );
    assert!(
        ext_tpl.contains("<xr:Property>Template</xr:Property>")
            && ext_tpl.contains("<xr:State>Extended</xr:State>"),
        "{ext_tpl}"
    );
    assert!(
        ext_tpl.contains("<TemplateType>TextDocument</TemplateType>"),
        "{ext_tpl}"
    );
    assert!(
        xml("Reports/TemplateReport/Templates/ExtendedTextTpl/Ext/Template.txt")
            .contains("Sample extended text template body")
    );
    let bare_tpl = xml("Reports/TemplateReport/Templates/BareAdoptedTpl.xml");
    assert!(
        bare_tpl.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{bare_tpl}"
    );
    assert!(!bare_tpl.contains("<xr:PropertyState>"), "{bare_tpl}");

    // c13 (#1216): Adopted ChartOfAccounts.
    let coa = xml("ChartsOfAccounts/InheritedAccounts.xml");
    assert!(
        coa.contains("<ObjectBelonging>Adopted</ObjectBelonging>"),
        "{coa}"
    );
    assert!(
        coa.contains("<ExtendedConfigurationObject>bb000000-0000-4000-8000-000000000205</ExtendedConfigurationObject>"),
        "{coa}"
    );
    assert!(
        coa.contains("ChartOfAccountsExtDimensionTypesRow.InheritedAccounts"),
        "{coa}"
    );

    // Negative check: Extended template without sidecar must fail closed.
    let missing_sidecar = Project::from_tree(
        SourceTree::new(
            project
                .tree()
                .entries()
                .iter()
                .filter(|entry| {
                    entry.path().as_str()
                        != "src/Reports/TemplateReport/Templates/ExtendedTextTpl/Template.txt"
                })
                .cloned()
                .collect(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(
        edt_to_xml(&missing_sidecar, &chart_options())
            .unwrap_err()
            .to_string()
            .contains("without a body sidecar")
    );
}
