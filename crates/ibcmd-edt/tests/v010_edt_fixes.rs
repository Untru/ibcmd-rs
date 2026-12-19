use formats_xml::form::{
    FormDialect, read_chart_sidecar, read_form, read_list_settings_dcss, write_chart_sidecar,
    write_form,
};
use ibcmd_edt::{
    ConversionOptions, Disposition, Project, ReaderLimits, edt_to_xml, read_directory_source,
    read_xml_source, xml_to_edt,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree, publish_new_with_limits};
use morph1c_core::version::{FormatVersion, with_roundtrip_target};
use std::path::Path;

fn options_2_20() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.20".into(),
        runtime_version: Some("8.3.27".into()),
    }
}

fn options_2_21() -> ConversionOptions {
    ConversionOptions {
        edt_version: "2025.2.3".into(),
        xml_dialect: "2.21".into(),
        runtime_version: Some("8.5.1".into()),
    }
}

fn tree_with_entries(entries: Vec<(&str, Vec<u8>)>) -> SourceTree {
    let entries = entries
        .into_iter()
        .map(|(path, bytes)| {
            SourceEntry::from_bytes(SourcePath::new(path).unwrap(), bytes).unwrap()
        })
        .collect();
    SourceTree::new(entries).unwrap()
}

fn find_utf8(tree: &SourceTree, path: &str) -> String {
    let entry = tree
        .entries()
        .iter()
        .find(|entry| entry.path().as_str() == path)
        .unwrap_or_else(|| panic!("missing entry {path}"));
    std::str::from_utf8(entry.bytes()).unwrap().to_owned()
}

fn find_bytes<'a>(tree: &'a SourceTree, path: &str) -> &'a [u8] {
    tree.entries()
        .iter()
        .find(|entry| entry.path().as_str() == path)
        .unwrap_or_else(|| panic!("missing entry {path}"))
        .bytes()
}

fn strip_provenance(tree: &SourceTree) -> SourceTree {
    SourceTree::new(
        tree.entries()
            .iter()
            .filter(|entry| !entry.path().as_str().starts_with(".ibcmd-provenance/"))
            .cloned()
            .collect(),
    )
    .unwrap()
}

fn minimal_edt_config_project(extra: Vec<(&str, Vec<u8>)>) -> Project {
    let src = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/subsystem-ci/src"
    ));
    let xml = read_xml_source(src, ReaderLimits::default()).unwrap();
    let edt = xml_to_edt(&xml, &options_2_21()).unwrap();
    let mut entries: Vec<SourceEntry> = strip_provenance(&edt.tree).entries().to_vec();
    for (path, bytes) in extra {
        entries.retain(|entry| entry.path().as_str() != path);
        entries.push(SourceEntry::from_bytes(SourcePath::new(path).unwrap(), bytes).unwrap());
    }
    Project::from_tree(SourceTree::new(entries).unwrap()).unwrap()
}

fn minimal_edt_extension_project(config_tail: &str, extra: Vec<(&str, Vec<u8>)>) -> Project {
    let ext_root =
        include_str!("fixtures/extension-adoption/edt/src/Configuration/Configuration.mdo");
    let (header, _) = ext_root.split_once("<styleItems>").unwrap();
    let ext_mdo = format!(
        "{}{config_tail}</mdclass:Configuration>",
        header.replace("8.5.1", "8.3.27")
    );
    let mut entries = vec![
        (
            ".project",
            include_bytes!("fixtures/extension-adoption/edt/.project").to_vec(),
        ),
        (
            "DT-INF/PROJECT.PMF",
            b"Manifest-Version: 1.0\r\nRuntime-Version: 8.3.27\r\nBase-Project: ExtensionBase\r\n"
                .to_vec(),
        ),
        ("src/Configuration/Configuration.mdo", ext_mdo.into_bytes()),
    ];
    entries.extend(extra);
    Project::from_tree(tree_with_entries(entries)).unwrap()
}

fn minimal_edt_form_xml() -> Vec<u8> {
    concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<form:Form xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:form=\"http://g5.1c.ru/v8/dt/form\">\r\n",
        "  <autoCommandBar>\r\n",
        "    <name>FormCommandBar</name>\r\n",
        "    <id>-1</id>\r\n",
        "    <horizontalAlign>Left</horizontalAlign>\r\n",
        "    <autoFill>true</autoFill>\r\n",
        "  </autoCommandBar>\r\n",
        "  <autoTitle>true</autoTitle>\r\n",
        "  <autoUrl>true</autoUrl>\r\n",
        "  <group>Vertical</group>\r\n",
        "  <autoFillCheck>true</autoFillCheck>\r\n",
        "  <allowFormCustomize>true</allowFormCustomize>\r\n",
        "  <enabled>true</enabled>\r\n",
        "  <showTitle>true</showTitle>\r\n",
        "  <showCloseButton>true</showCloseButton>\r\n",
        "  <commandInterface>\r\n",
        "    <navigationPanel/>\r\n",
        "    <commandBar/>\r\n",
        "  </commandInterface>\r\n",
        "</form:Form>\r\n",
    )
    .as_bytes()
    .to_vec()
}

// ============================================================================
// #1301, #1321, #1322, #1327: EDT .suppress files (forms, suppressed attr,
// containments, SuppressSubsystem for top-level and nested Subsystems)
// ============================================================================

#[test]
fn edt_suppress_variants_convert_cleanly_in_extension_and_configuration() {
    let command_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonCommand xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000001\">\r\n",
        "  <name>ProbeCommand</name>\r\n",
        "  <group>ActionsPanelTools</group>\r\n",
        "  <commandParameterType/>\r\n",
        "  <representation>Auto</representation>\r\n",
        "</mdclass:CommonCommand>\r\n",
    );
    let job_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:ScheduledJob xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000002\">\r\n",
        "  <name>ProbeJob</name>\r\n",
        "  <methodName>CommonModule.ProbeMod.Run</methodName>\r\n",
        "  <predefined>true</predefined>\r\n",
        "</mdclass:ScheduledJob>\r\n",
    );
    let common_form_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonForm xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000003\">\r\n",
        "  <name>ProbeCommonForm</name>\r\n",
        "  <usePurposes>PersonalComputer</usePurposes>\r\n",
        "</mdclass:CommonForm>\r\n",
    );
    let processor_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:DataProcessor xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000004\">\r\n",
        "  <producedTypes>\r\n",
        "    <objectType typeId=\"a1000000-0000-4000-8000-000000000005\" valueTypeId=\"a1000000-0000-4000-8000-000000000006\"/>\r\n",
        "    <managerType typeId=\"a1000000-0000-4000-8000-000000000007\" valueTypeId=\"a1000000-0000-4000-8000-000000000008\"/>\r\n",
        "  </producedTypes>\r\n",
        "  <name>ProbeProcessor</name>\r\n",
        "  <useStandardCommands>true</useStandardCommands>\r\n",
        "  <forms uuid=\"a1000000-0000-4000-8000-000000000009\">\r\n",
        "    <name>MainForm</name>\r\n",
        "    <usePurposes>PersonalComputer</usePurposes>\r\n",
        "  </forms>\r\n",
        "</mdclass:DataProcessor>\r\n",
    );
    let parent_sub_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:Subsystem xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000010\">\r\n",
        "  <name>ParentSection</name>\r\n",
        "  <includeInCommandInterface>true</includeInCommandInterface>\r\n",
        "  <subsystems>ChildSection</subsystems>\r\n",
        "</mdclass:Subsystem>\r\n",
    );
    let child_sub_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:Subsystem xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000011\">\r\n",
        "  <name>ChildSection</name>\r\n",
        "  <includeInCommandInterface>true</includeInCommandInterface>\r\n",
        "  <parentSubsystem>Subsystem.ParentSection</parentSubsystem>\r\n",
        "</mdclass:Subsystem>\r\n",
    );

    let suppress_paths = [
        "src/ScheduledJobs/ProbeJob/ProbeJob.suppress",
        "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
        "src/CommonForms/ProbeCommonForm/Form.suppress",
        "src/DataProcessors/ProbeProcessor/Forms/MainForm/Form.suppress",
        "src/Subsystems/ParentSection/ParentSection.suppress",
        "src/Subsystems/ParentSection/Subsystems/ChildSection/ChildSection.suppress",
    ];
    let object_files = vec![
        (
            "src/CommonCommands/ProbeCommand/ProbeCommand.mdo",
            command_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            include_bytes!("fixtures/v010-edt-fixes/common-command-containments.suppress").to_vec(),
        ),
        (
            "src/ScheduledJobs/ProbeJob/ProbeJob.mdo",
            job_mdo.as_bytes().to_vec(),
        ),
        (
            "src/ScheduledJobs/ProbeJob/ProbeJob.suppress",
            include_bytes!("fixtures/v010-edt-fixes/scheduled-job-suppressed.suppress").to_vec(),
        ),
        (
            "src/CommonForms/ProbeCommonForm/ProbeCommonForm.mdo",
            common_form_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonForms/ProbeCommonForm/Form.form",
            minimal_edt_form_xml(),
        ),
        (
            "src/CommonForms/ProbeCommonForm/Form.suppress",
            include_bytes!("fixtures/v010-edt-fixes/common-form.suppress").to_vec(),
        ),
        (
            "src/DataProcessors/ProbeProcessor/ProbeProcessor.mdo",
            processor_mdo.as_bytes().to_vec(),
        ),
        (
            "src/DataProcessors/ProbeProcessor/Forms/MainForm/Form.form",
            minimal_edt_form_xml(),
        ),
        (
            "src/DataProcessors/ProbeProcessor/Forms/MainForm/Form.suppress",
            include_bytes!("fixtures/v010-edt-fixes/nested-form.suppress").to_vec(),
        ),
        (
            "src/Subsystems/ParentSection/ParentSection.mdo",
            parent_sub_mdo.as_bytes().to_vec(),
        ),
        (
            "src/Subsystems/ParentSection/ParentSection.suppress",
            include_bytes!("fixtures/v010-edt-fixes/subsystem-root.suppress").to_vec(),
        ),
        (
            "src/Subsystems/ParentSection/Subsystems/ChildSection/ChildSection.mdo",
            child_sub_mdo.as_bytes().to_vec(),
        ),
        (
            "src/Subsystems/ParentSection/Subsystems/ChildSection/ChildSection.suppress",
            include_bytes!("fixtures/v010-edt-fixes/subsystem-nested.suppress").to_vec(),
        ),
    ];

    let ext_tail = concat!(
        "<subsystems>Subsystem.ParentSection</subsystems>",
        "<scheduledJobs>ScheduledJob.ProbeJob</scheduledJobs>",
        "<commonForms>CommonForm.ProbeCommonForm</commonForms>",
        "<commonCommands>CommonCommand.ProbeCommand</commonCommands>",
        "<dataProcessors>DataProcessor.ProbeProcessor</dataProcessors>",
    );
    let ext_project = minimal_edt_extension_project(ext_tail, object_files.clone());
    let ext_mem = edt_to_xml(&ext_project, &options_2_20()).expect("extension memory convert");
    assert!(
        !ext_mem
            .tree
            .entries()
            .iter()
            .any(|entry| entry.path().as_str().ends_with(".suppress")),
        ".suppress files must not leak into Designer XML"
    );
    for expected in suppress_paths {
        assert!(
            ext_mem
                .accounting
                .iter()
                .any(|entry| entry.path.as_str() == expected
                    && entry.disposition == Disposition::Converted),
            "missing accounting entry for {expected}"
        );
    }

    // Directory route must match in-memory conversion.
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("ext-edt");
    publish_new_with_limits(ext_project.tree(), &installed, ReaderLimits::default()).unwrap();
    let ext_disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options_2_20())
        .expect("extension directory convert");
    for expected in suppress_paths {
        assert!(
            ext_disk
                .accounting
                .iter()
                .any(|entry| entry.path == expected && entry.disposition == Disposition::Converted),
            "missing directory accounting entry for {expected}"
        );
    }

    // Non-extension configuration route (`read_ide_suppressions`) must also accept all variants.
    let base_cfg = minimal_edt_config_project(vec![]);
    let cfg_mdo = find_utf8(base_cfg.tree(), "src/Configuration/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        concat!(
            "  <subsystems>Subsystem.ParentSection</subsystems>\r\n",
            "  <scheduledJobs>ScheduledJob.ProbeJob</scheduledJobs>\r\n",
            "  <commonForms>CommonForm.ProbeCommonForm</commonForms>\r\n",
            "  <commonCommands>CommonCommand.ProbeCommand</commonCommands>\r\n",
            "  <dataProcessors>DataProcessor.ProbeProcessor</dataProcessors>\r\n",
            "</mdclass:Configuration>",
        ),
    );
    let mut cfg_files = vec![("src/Configuration/Configuration.mdo", cfg_mdo.into_bytes())];
    cfg_files.extend(object_files);
    let cfg_project = minimal_edt_config_project(cfg_files);
    let cfg_mem = edt_to_xml(&cfg_project, &options_2_21()).expect("config memory convert");
    for expected in suppress_paths {
        assert!(
            cfg_mem
                .accounting
                .iter()
                .any(|entry| entry.path.as_str() == expected
                    && entry.disposition == Disposition::Converted),
            "missing config accounting entry for {expected}"
        );
    }
}

#[test]
fn edt_suppress_rejects_malformed_root_attrs_containments_and_orphan_form_suppress() {
    let command_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonCommand xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000021\">\r\n",
        "  <name>ProbeCommand</name>\r\n",
        "  <group>ActionsPanelTools</group>\r\n",
        "  <commandParameterType/>\r\n",
        "  <representation>Auto</representation>\r\n",
        "</mdclass:CommonCommand>\r\n",
    );
    let common_form_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonForm xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a1000000-0000-4000-8000-000000000022\">\r\n",
        "  <name>ProbeCommonForm</name>\r\n",
        "  <usePurposes>PersonalComputer</usePurposes>\r\n",
        "</mdclass:CommonForm>\r\n",
    );
    let base_entries = || {
        vec![
            (
                "src/CommonCommands/ProbeCommand/ProbeCommand.mdo",
                command_mdo.as_bytes().to_vec(),
            ),
            (
                "src/CommonForms/ProbeCommonForm/ProbeCommonForm.mdo",
                common_form_mdo.as_bytes().to_vec(),
            ),
        ]
    };

    let bad_cases: &[(&str, &str, &str, bool)] = &[
        (
            "invalid_suppressed_value",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" suppressed=\"maybe\" fqn=\"CommonCommand.ProbeCommand\">\n  <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n</suppress:SuppressGenericObject>\n",
            false,
        ),
        (
            "unknown_root_attribute",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" extra=\"true\" fqn=\"CommonCommand.ProbeCommand\">\n  <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n</suppress:SuppressGenericObject>\n",
            false,
        ),
        (
            "unknown_root_element",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressUnknown xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" fqn=\"CommonCommand.ProbeCommand\">\n  <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n</suppress:SuppressUnknown>\n",
            false,
        ),
        (
            "suppress_subsystem_on_non_subsystem",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressSubsystem xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" fqn=\"CommonCommand.ProbeCommand\">\n  <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n</suppress:SuppressSubsystem>\n",
            false,
        ),
        (
            "empty_containment",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" fqn=\"CommonCommand.ProbeCommand\">\n  <containments fqn=\"commands:ProbeCommand\"/>\n</suppress:SuppressGenericObject>\n",
            false,
        ),
        (
            "containment_missing_fqn",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" fqn=\"CommonCommand.ProbeCommand\">\n  <containments>\n    <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n  </containments>\n</suppress:SuppressGenericObject>\n",
            false,
        ),
        (
            "containment_duplicate_key",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" fqn=\"CommonCommand.ProbeCommand\">\n  <containments fqn=\"commands:ProbeCommand\">\n    <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n    <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n  </containments>\n</suppress:SuppressGenericObject>\n",
            false,
        ),
        (
            "suppressed_true_without_entries",
            "src/CommonCommands/ProbeCommand/ProbeCommand.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" suppressed=\"true\" fqn=\"CommonCommand.ProbeCommand\"/>\n",
            false,
        ),
        (
            "form_suppress_without_form_body",
            "src/CommonForms/ProbeCommonForm/Form.suppress",
            include_str!("fixtures/v010-edt-fixes/common-form.suppress"),
            false,
        ),
        (
            "form_suppress_mismatched_fqn",
            "src/CommonForms/ProbeCommonForm/Form.suppress",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<suppress:SuppressGenericObject xmlns:suppress=\"http://g5.1c.ru/v8/dt/check/suppress/model\" fqn=\"CommonForm.OtherForm\">\n  <suppressions key=\"com.e1c.v8codestyle.md:extension-md-object-prefix\" value=\"true\"/>\n</suppress:SuppressGenericObject>\n",
            true,
        ),
    ];

    for (label, path, content, include_form_body) in bad_cases {
        let mut entries = base_entries();
        if *include_form_body {
            entries.push((
                "src/CommonForms/ProbeCommonForm/Form.form",
                minimal_edt_form_xml(),
            ));
        }
        entries.push((path, content.as_bytes().to_vec()));
        let project = minimal_edt_extension_project(
            "<commonCommands>CommonCommand.ProbeCommand</commonCommands><commonForms>CommonForm.ProbeCommonForm</commonForms>",
            entries,
        );
        assert!(
            edt_to_xml(&project, &options_2_20()).is_err(),
            "{label} must fail closed"
        );
    }
}

// ============================================================================
// #1302: Adopted CommonCommand and child Command standard command groups
// ============================================================================

#[test]
fn edt_adopted_common_command_accepts_all_standard_groups_and_rejects_unknown() {
    let valid_groups = [
        "NavigationPanelOrdinary",
        "NavigationPanelImportant",
        "NavigationPanelSeeAlso",
        "ActionsPanelCreate",
        "ActionsPanelTools",
        "ActionsPanelReports",
        "FormNavigationPanelGoTo",
        "FormNavigationPanelImportant",
        "FormNavigationPanelSeeAlso",
        "FormCommandBarImportant",
        "FormCommandBarCreateBasedOn",
        "CommandGroup.CustomGroup",
    ];
    let make_command = |group: &str| {
        format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
                "<mdclass:CommonCommand xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
                "xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" ",
                "xmlns:mdclassExtension=\"http://g5.1c.ru/v8/dt/metadata/mdclass/extension\" ",
                "uuid=\"a2000000-0000-4000-8000-000000000001\" ",
                "extendedConfigurationObject=\"a2000000-0000-4000-8000-000000000002\">\r\n",
                "  <name>AdoptedCmd</name>\r\n",
                "  <objectBelonging>Adopted</objectBelonging>\r\n",
                "  <extension xsi:type=\"mdclassExtension:BasicCommandExtension\">\r\n",
                "    <extendedConfigurationObject>Checked</extendedConfigurationObject>\r\n",
                "    <group>Checked</group>\r\n",
                "    <commandParameterTypeExtension/>\r\n",
                "    <commandModule>Extended</commandModule>\r\n",
                "  </extension>\r\n",
                "  <group>{group}</group>\r\n",
                "</mdclass:CommonCommand>\r\n",
            ),
            group = group,
        )
    };

    for group in valid_groups {
        let project = minimal_edt_extension_project(
            "<commonCommands>CommonCommand.AdoptedCmd</commonCommands>",
            vec![
                (
                    "src/CommonCommands/AdoptedCmd/AdoptedCmd.mdo",
                    make_command(group).into_bytes(),
                ),
                (
                    "src/CommonCommands/AdoptedCmd/CommandModule.bsl",
                    b"// command module\r\n".to_vec(),
                ),
            ],
        );
        let converted = edt_to_xml(&project, &options_2_20())
            .unwrap_or_else(|e| panic!("group {group} must convert: {e}"));
        let xml = find_utf8(&converted.tree, "CommonCommands/AdoptedCmd.xml");
        assert!(xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(xml.contains(&format!("<Group>{group}</Group>")));
        assert!(xml.contains("<xr:Property>CommandModule</xr:Property>"));
    }

    // Adopted child Command on Document must also accept standard command groups (e.g. FormNavigationPanelGoTo).
    let doc_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:Document xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
        "xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" ",
        "xmlns:mdclassExtension=\"http://g5.1c.ru/v8/dt/metadata/mdclass/extension\" ",
        "uuid=\"a2000000-0000-4000-8000-000000000010\" ",
        "extendedConfigurationObject=\"a2000000-0000-4000-8000-000000000011\">\r\n",
        "  <producedTypes>\r\n",
        "    <objectType typeId=\"a2000000-0000-4000-8000-000000000012\" valueTypeId=\"a2000000-0000-4000-8000-000000000013\"/>\r\n",
        "    <refType typeId=\"a2000000-0000-4000-8000-000000000014\" valueTypeId=\"a2000000-0000-4000-8000-000000000015\"/>\r\n",
        "    <selectionType typeId=\"a2000000-0000-4000-8000-000000000016\" valueTypeId=\"a2000000-0000-4000-8000-000000000017\"/>\r\n",
        "    <listType typeId=\"a2000000-0000-4000-8000-000000000018\" valueTypeId=\"a2000000-0000-4000-8000-000000000019\"/>\r\n",
        "    <managerType typeId=\"a2000000-0000-4000-8000-000000000020\" valueTypeId=\"a2000000-0000-4000-8000-000000000021\"/>\r\n",
        "  </producedTypes>\r\n",
        "  <name>AdoptedDoc</name>\r\n",
        "  <objectBelonging>Adopted</objectBelonging>\r\n",
        "  <extension xsi:type=\"mdclassExtension:DocumentExtension\">\r\n",
        "    <extendedConfigurationObject>Checked</extendedConfigurationObject>\r\n",
        "  </extension>\r\n",
        "  <commands uuid=\"a2000000-0000-4000-8000-000000000022\" extendedConfigurationObject=\"a2000000-0000-4000-8000-000000000023\">\r\n",
        "    <name>GoToItem</name>\r\n",
        "    <objectBelonging>Adopted</objectBelonging>\r\n",
        "    <extension xsi:type=\"mdclassExtension:BasicCommandExtension\">\r\n",
        "      <extendedConfigurationObject>Checked</extendedConfigurationObject>\r\n",
        "      <group>Checked</group>\r\n",
        "      <commandParameterTypeExtension/>\r\n",
        "    </extension>\r\n",
        "    <group>FormNavigationPanelGoTo</group>\r\n",
        "  </commands>\r\n",
        "</mdclass:Document>\r\n",
    );
    let doc_project = minimal_edt_extension_project(
        "<documents>Document.AdoptedDoc</documents>",
        vec![(
            "src/Documents/AdoptedDoc/AdoptedDoc.mdo",
            doc_mdo.as_bytes().to_vec(),
        )],
    );
    let doc_out = edt_to_xml(&doc_project, &options_2_20()).expect("child command convert");
    assert!(
        find_utf8(&doc_out.tree, "Documents/AdoptedDoc.xml")
            .contains("<Group>FormNavigationPanelGoTo</Group>")
    );

    // Invalid groups must remain rejected.
    for bad in [
        "UnknownPanelGroup",
        "FormCommandBarPrint",
        " NavigationPanelOrdinary ",
        "CommandGroup.Bad.Name",
    ] {
        let project = minimal_edt_extension_project(
            "<commonCommands>CommonCommand.AdoptedCmd</commonCommands>",
            vec![
                (
                    "src/CommonCommands/AdoptedCmd/AdoptedCmd.mdo",
                    make_command(bad).into_bytes(),
                ),
                (
                    "src/CommonCommands/AdoptedCmd/CommandModule.bsl",
                    b"// command module\r\n".to_vec(),
                ),
            ],
        );
        assert!(
            edt_to_xml(&project, &options_2_20()).is_err(),
            "invalid command group {bad:?} must fail closed"
        );
    }
}

// ============================================================================
// #1303 + chained c05 bugs: pure-LF Flowchart.scheme / Template.scheme,
// pure-LF Chart.chart, and empty open/close ListSettings.dcss groups
// ============================================================================

#[test]
fn edt_pure_lf_flowchart_and_graphical_template_convert_to_canonical_designer_and_reject_mixed() {
    let bp_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:BusinessProcess xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a3000000-0000-4000-8000-000000000001\">\r\n",
        "  <producedTypes>\r\n",
        "    <objectType typeId=\"a3000000-0000-4000-8000-000000000002\" valueTypeId=\"a3000000-0000-4000-8000-000000000003\"/>\r\n",
        "    <refType typeId=\"a3000000-0000-4000-8000-000000000004\" valueTypeId=\"a3000000-0000-4000-8000-000000000005\"/>\r\n",
        "    <selectionType typeId=\"a3000000-0000-4000-8000-000000000006\" valueTypeId=\"a3000000-0000-4000-8000-000000000007\"/>\r\n",
        "    <listType typeId=\"a3000000-0000-4000-8000-000000000008\" valueTypeId=\"a3000000-0000-4000-8000-000000000009\"/>\r\n",
        "    <managerType typeId=\"a3000000-0000-4000-8000-000000000010\" valueTypeId=\"a3000000-0000-4000-8000-000000000011\"/>\r\n",
        "    <routePointRef typeId=\"a3000000-0000-4000-8000-000000000012\" valueTypeId=\"a3000000-0000-4000-8000-000000000013\"/>\r\n",
        "  </producedTypes>\r\n",
        "  <name>ProbeProcess</name>\r\n",
        "  <useStandardCommands>true</useStandardCommands>\r\n",
        "  <editType>InDialog</editType>\r\n",
        "  <numberType>String</numberType>\r\n",
        "  <numberLength>9</numberLength>\r\n",
        "  <numberAllowedLength>Variable</numberAllowedLength>\r\n",
        "  <checkUnique>true</checkUnique>\r\n",
        "  <autonumbering>true</autonumbering>\r\n",
        "</mdclass:BusinessProcess>\r\n",
    );
    let tmpl_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonTemplate xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a3000000-0000-4000-8000-000000000020\">\r\n",
        "  <name>ProbeSchemeTemplate</name>\r\n",
        "  <templateType>GraphicalSchema</templateType>\r\n",
        "</mdclass:CommonTemplate>\r\n",
    );
    let lf_scheme = include_bytes!("fixtures/v010-edt-fixes/flowchart-lf.scheme").to_vec();
    assert!(!lf_scheme.contains(&b'\r'), "fixture must be pure LF");

    let base_cfg = minimal_edt_config_project(vec![]);
    let cfg_mdo = find_utf8(base_cfg.tree(), "src/Configuration/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        concat!(
            "  <commonTemplates>CommonTemplate.ProbeSchemeTemplate</commonTemplates>\r\n",
            "  <businessProcesses>BusinessProcess.ProbeProcess</businessProcesses>\r\n",
            "</mdclass:Configuration>",
        ),
    );
    let project = minimal_edt_config_project(vec![
        (
            "src/Configuration/Configuration.mdo",
            cfg_mdo.as_bytes().to_vec(),
        ),
        (
            "src/BusinessProcesses/ProbeProcess/ProbeProcess.mdo",
            bp_mdo.as_bytes().to_vec(),
        ),
        (
            "src/BusinessProcesses/ProbeProcess/Flowchart.scheme",
            lf_scheme.clone(),
        ),
        (
            "src/CommonTemplates/ProbeSchemeTemplate/ProbeSchemeTemplate.mdo",
            tmpl_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonTemplates/ProbeSchemeTemplate/Template.scheme",
            lf_scheme.clone(),
        ),
    ]);

    let converted = edt_to_xml(&project, &options_2_21()).expect("pure-LF scheme convert");
    for out_path in [
        "BusinessProcesses/ProbeProcess/Ext/Flowchart.xml",
        "CommonTemplates/ProbeSchemeTemplate/Ext/Template.xml",
    ] {
        let out_bytes = find_bytes(&converted.tree, out_path);
        assert!(
            out_bytes.starts_with(b"\xEF\xBB\xBF"),
            "{out_path} must carry UTF-8 BOM"
        );
        let text = std::str::from_utf8(&out_bytes[3..]).unwrap();
        assert!(text.contains("version=\"2.21\""), "{out_path}: {text}");
        assert!(
            text.contains("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<GraphicalSchema"),
            "{out_path} must have canonical CRLF structural newlines"
        );
        assert!(
            text.contains("<v8:content>First line\nSecond line</v8:content>"),
            "{out_path} must preserve LF inside text nodes"
        );
    }

    // Directory route must agree.
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt-scheme");
    publish_new_with_limits(project.tree(), &installed, ReaderLimits::default()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options_2_21())
        .expect("directory pure-LF scheme convert");
    assert_eq!(
        std::fs::read(
            disk.stage_root()
                .join("BusinessProcesses/ProbeProcess/Ext/Flowchart.xml")
        )
        .unwrap(),
        find_bytes(
            &converted.tree,
            "BusinessProcesses/ProbeProcess/Ext/Flowchart.xml"
        )
    );

    // Rejection: mixed CRLF/LF, bare CR, and BOM must fail closed.
    let mixed = String::from_utf8(lf_scheme.clone())
        .unwrap()
        .replacen('\n', "\r\n", 1)
        .into_bytes();
    let bare_cr = String::from_utf8(lf_scheme.clone())
        .unwrap()
        .replacen('\n', "\r", 1)
        .into_bytes();
    let mut with_bom = b"\xEF\xBB\xBF".to_vec();
    with_bom.extend_from_slice(&lf_scheme);
    for (label, bad_bytes) in [("mixed", mixed), ("bare_cr", bare_cr), ("bom", with_bom)] {
        let bad_project = minimal_edt_config_project(vec![
            (
                "src/Configuration/Configuration.mdo",
                cfg_mdo.as_bytes().to_vec(),
            ),
            (
                "src/BusinessProcesses/ProbeProcess/ProbeProcess.mdo",
                bp_mdo.as_bytes().to_vec(),
            ),
            (
                "src/BusinessProcesses/ProbeProcess/Flowchart.scheme",
                bad_bytes,
            ),
        ]);
        assert!(
            edt_to_xml(&bad_project, &options_2_21()).is_err(),
            "Flowchart.scheme {label} must fail closed"
        );
    }
}

#[test]
fn edt_pure_lf_chart_sidecar_converts_and_rejects_mixed_and_bom() {
    let lf_chart = include_bytes!("fixtures/v010-edt-fixes/chart-lf.chart");
    assert!(!lf_chart.contains(&b'\r'), "fixture must be pure LF");
    let crlf_chart = std::str::from_utf8(lf_chart)
        .unwrap()
        .replace('\n', "\r\n")
        .into_bytes();

    let parsed_lf = read_chart_sidecar(lf_chart).expect("pure-LF Chart.chart must parse");
    let parsed_crlf = read_chart_sidecar(&crlf_chart).expect("CRLF Chart.chart must parse");
    assert_eq!(parsed_lf, parsed_crlf);
    assert_eq!(write_chart_sidecar(&parsed_lf).unwrap(), crlf_chart);

    // Rejections: mixed EOL, bare CR, BOM, single-line without EOL.
    let mixed = std::str::from_utf8(lf_chart)
        .unwrap()
        .replacen('\n', "\r\n", 1);
    assert!(read_chart_sidecar(mixed.as_bytes()).is_err());
    let bare_cr = std::str::from_utf8(lf_chart)
        .unwrap()
        .replacen('\n', "\r", 1);
    assert!(read_chart_sidecar(bare_cr.as_bytes()).is_err());
    let mut with_bom = b"\xEF\xBB\xBF".to_vec();
    with_bom.extend_from_slice(lf_chart);
    assert!(read_chart_sidecar(&with_bom).is_err());
    let no_eol = std::str::from_utf8(lf_chart).unwrap().replace('\n', "");
    assert!(read_chart_sidecar(no_eol.as_bytes()).is_err());

    // End-to-end CommonForm conversion carrying pure-LF Chart.chart sidecar.
    let common_form_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonForm xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a3000000-0000-4000-8000-000000000030\">\r\n",
        "  <name>ChartProbeForm</name>\r\n",
        "  <usePurposes>PersonalComputer</usePurposes>\r\n",
        "</mdclass:CommonForm>\r\n",
    );
    let chart_form = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<form:Form xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:form=\"http://g5.1c.ru/v8/dt/form\">\r\n",
        "  <autoCommandBar>\r\n",
        "    <name>FormCommandBar</name>\r\n",
        "    <id>-1</id>\r\n",
        "    <horizontalAlign>Left</horizontalAlign>\r\n",
        "    <autoFill>true</autoFill>\r\n",
        "  </autoCommandBar>\r\n",
        "  <autoTitle>true</autoTitle>\r\n",
        "  <autoUrl>true</autoUrl>\r\n",
        "  <group>Vertical</group>\r\n",
        "  <autoFillCheck>true</autoFillCheck>\r\n",
        "  <allowFormCustomize>true</allowFormCustomize>\r\n",
        "  <enabled>true</enabled>\r\n",
        "  <showTitle>true</showTitle>\r\n",
        "  <showCloseButton>true</showCloseButton>\r\n",
        "  <attributes>\r\n",
        "    <name>ProbeChart</name>\r\n",
        "    <id>1</id>\r\n",
        "    <valueType>\r\n",
        "      <types>Chart</types>\r\n",
        "    </valueType>\r\n",
        "    <view>\r\n",
        "      <common>true</common>\r\n",
        "    </view>\r\n",
        "    <edit>\r\n",
        "      <common>true</common>\r\n",
        "    </edit>\r\n",
        "    <extInfo xsi:type=\"form:ChartExtInfo\"/>\r\n",
        "  </attributes>\r\n",
        "  <commandInterface>\r\n",
        "    <navigationPanel/>\r\n",
        "    <commandBar/>\r\n",
        "  </commandInterface>\r\n",
        "</form:Form>\r\n",
    );
    let base_cfg = minimal_edt_config_project(vec![]);
    let cfg_mdo = find_utf8(base_cfg.tree(), "src/Configuration/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        "  <commonForms>CommonForm.ChartProbeForm</commonForms>\r\n</mdclass:Configuration>",
    );
    let project = minimal_edt_config_project(vec![
        ("src/Configuration/Configuration.mdo", cfg_mdo.into_bytes()),
        (
            "src/CommonForms/ChartProbeForm/ChartProbeForm.mdo",
            common_form_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonForms/ChartProbeForm/Form.form",
            chart_form.as_bytes().to_vec(),
        ),
        (
            "src/CommonForms/ChartProbeForm/Attributes/ProbeChart/ExtInfo/Chart.chart",
            lf_chart.to_vec(),
        ),
    ]);
    let converted = edt_to_xml(&project, &options_2_21()).expect("pure-LF Chart.chart convert");
    assert!(
        find_utf8(&converted.tree, "CommonForms/ChartProbeForm/Ext/Form.xml")
            .contains("d4p1:Chart")
    );
}

#[test]
fn edt_list_settings_empty_open_close_groups_parse_and_reject_non_whitespace_text() {
    let lf_dcss = include_bytes!("fixtures/v010-edt-fixes/list-settings-empty-groups.dcss");
    let crlf_dcss = std::str::from_utf8(lf_dcss)
        .unwrap()
        .replace('\n', "\r\n")
        .into_bytes();

    let parsed_lf = read_list_settings_dcss(lf_dcss).expect("LF empty open/close groups");
    let parsed_crlf = read_list_settings_dcss(&crlf_dcss).expect("CRLF empty open/close groups");
    assert!(parsed_lf.filter.is_some());
    assert!(parsed_lf.order.is_some());
    assert!(parsed_lf.conditional_appearance.is_some());
    assert!(parsed_crlf.filter.is_some());

    // Rejections: non-whitespace text or unknown child inside <filter> / <conditionalAppearance>.
    let bad_text = std::str::from_utf8(lf_dcss)
        .unwrap()
        .replace("<filter>\n\t</filter>", "<filter>unexpected</filter>");
    assert!(
        read_list_settings_dcss(bad_text.as_bytes()).is_err(),
        "non-whitespace text inside <filter> must fail closed"
    );
    let bad_child = std::str::from_utf8(lf_dcss).unwrap().replace(
        "<conditionalAppearance>\n\t</conditionalAppearance>",
        "<conditionalAppearance><unknown/></conditionalAppearance>",
    );
    assert!(
        read_list_settings_dcss(bad_child.as_bytes()).is_err(),
        "unknown child inside <conditionalAppearance> must fail closed"
    );

    // End-to-end CommonForm with DynamicList + ListSettings.dcss containing empty open/close groups.
    let common_form_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:CommonForm xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a3000000-0000-4000-8000-000000000040\">\r\n",
        "  <name>ListProbeForm</name>\r\n",
        "  <usePurposes>PersonalComputer</usePurposes>\r\n",
        "</mdclass:CommonForm>\r\n",
    );
    let list_form = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<form:Form xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:form=\"http://g5.1c.ru/v8/dt/form\">\r\n",
        "  <autoCommandBar>\r\n",
        "    <name>FormCommandBar</name>\r\n",
        "    <id>-1</id>\r\n",
        "    <horizontalAlign>Left</horizontalAlign>\r\n",
        "    <autoFill>true</autoFill>\r\n",
        "  </autoCommandBar>\r\n",
        "  <autoTitle>true</autoTitle>\r\n",
        "  <autoUrl>true</autoUrl>\r\n",
        "  <group>Vertical</group>\r\n",
        "  <autoFillCheck>true</autoFillCheck>\r\n",
        "  <allowFormCustomize>true</allowFormCustomize>\r\n",
        "  <enabled>true</enabled>\r\n",
        "  <showTitle>true</showTitle>\r\n",
        "  <showCloseButton>true</showCloseButton>\r\n",
        "  <attributes>\r\n",
        "    <name>ProbeList</name>\r\n",
        "    <id>1</id>\r\n",
        "    <valueType>\r\n",
        "      <types>DynamicList</types>\r\n",
        "    </valueType>\r\n",
        "    <view>\r\n",
        "      <common>true</common>\r\n",
        "    </view>\r\n",
        "    <edit>\r\n",
        "      <common>true</common>\r\n",
        "    </edit>\r\n",
        "    <extInfo xsi:type=\"form:DynamicListExtInfo\">\r\n",
        "      <autoFillAvailableFields>true</autoFillAvailableFields>\r\n",
        "      <autoSaveUserSettings>true</autoSaveUserSettings>\r\n",
        "      <getInvisibleFieldPresentations>true</getInvisibleFieldPresentations>\r\n",
        "    </extInfo>\r\n",
        "  </attributes>\r\n",
        "  <commandInterface>\r\n",
        "    <navigationPanel/>\r\n",
        "    <commandBar/>\r\n",
        "  </commandInterface>\r\n",
        "</form:Form>\r\n",
    );
    let base_cfg = minimal_edt_config_project(vec![]);
    let cfg_mdo = find_utf8(base_cfg.tree(), "src/Configuration/Configuration.mdo").replace(
        "</mdclass:Configuration>",
        "  <commonForms>CommonForm.ListProbeForm</commonForms>\r\n</mdclass:Configuration>",
    );
    let project = minimal_edt_config_project(vec![
        ("src/Configuration/Configuration.mdo", cfg_mdo.into_bytes()),
        (
            "src/CommonForms/ListProbeForm/ListProbeForm.mdo",
            common_form_mdo.as_bytes().to_vec(),
        ),
        (
            "src/CommonForms/ListProbeForm/Form.form",
            list_form.as_bytes().to_vec(),
        ),
        (
            "src/CommonForms/ListProbeForm/Attributes/ProbeList/ExtInfo/ListSettings.dcss",
            lf_dcss.to_vec(),
        ),
    ]);
    let converted = edt_to_xml(&project, &options_2_21()).expect("ListSettings.dcss convert");
    assert!(
        find_utf8(&converted.tree, "CommonForms/ListProbeForm/Ext/Form.xml")
            .contains("<ListSettings>")
    );
}

// ============================================================================
// #1305: Adopted ChartOfCharacteristicTypes carrying <forms> + Forms/
// ============================================================================

#[test]
fn edt_adopted_chart_of_characteristic_types_with_forms_converts_cleanly() {
    let cct_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:ChartOfCharacteristicTypes xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
        "xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" ",
        "xmlns:mdclassExtension=\"http://g5.1c.ru/v8/dt/metadata/mdclass/extension\" ",
        "uuid=\"a5000000-0000-4000-8000-000000000001\" ",
        "extendedConfigurationObject=\"a5000000-0000-4000-8000-000000000002\">\r\n",
        "  <producedTypes>\r\n",
        "    <objectType typeId=\"a5000000-0000-4000-8000-000000000003\" valueTypeId=\"a5000000-0000-4000-8000-000000000004\"/>\r\n",
        "    <refType typeId=\"a5000000-0000-4000-8000-000000000005\" valueTypeId=\"a5000000-0000-4000-8000-000000000006\"/>\r\n",
        "    <selectionType typeId=\"a5000000-0000-4000-8000-000000000007\" valueTypeId=\"a5000000-0000-4000-8000-000000000008\"/>\r\n",
        "    <listType typeId=\"a5000000-0000-4000-8000-000000000009\" valueTypeId=\"a5000000-0000-4000-8000-000000000010\"/>\r\n",
        "    <managerType typeId=\"a5000000-0000-4000-8000-000000000011\" valueTypeId=\"a5000000-0000-4000-8000-000000000012\"/>\r\n",
        "    <containerType typeId=\"a5000000-0000-4000-8000-000000000013\" valueTypeId=\"a5000000-0000-4000-8000-000000000014\"/>\r\n",
        "  </producedTypes>\r\n",
        "  <name>AdoptedKinds</name>\r\n",
        "  <objectBelonging>Adopted</objectBelonging>\r\n",
        "  <extension xsi:type=\"mdclassExtension:ChartOfCharacteristicTypesExtension\">\r\n",
        "    <extendedConfigurationObject>Checked</extendedConfigurationObject>\r\n",
        "    <typeExtension/>\r\n",
        "    <codeLength>Checked</codeLength>\r\n",
        "    <codeAllowedLength>Checked</codeAllowedLength>\r\n",
        "    <descriptionLength>Checked</descriptionLength>\r\n",
        "    <predefined>Checked</predefined>\r\n",
        "  </extension>\r\n",
        "  <codeLength>9</codeLength>\r\n",
        "  <codeAllowedLength>Variable</codeAllowedLength>\r\n",
        "  <descriptionLength>100</descriptionLength>\r\n",
        "  <forms uuid=\"a5000000-0000-4000-8000-000000000015\" extendedConfigurationObject=\"a5000000-0000-4000-8000-000000000016\">\r\n",
        "    <name>ItemForm</name>\r\n",
        "    <objectBelonging>Adopted</objectBelonging>\r\n",
        "    <extension xsi:type=\"mdclassExtension:BasicFormExtension\">\r\n",
        "      <extendedConfigurationObject>Checked</extendedConfigurationObject>\r\n",
        "      <form>Extended</form>\r\n",
        "    </extension>\r\n",
        "  </forms>\r\n",
        "  <forms uuid=\"a5000000-0000-4000-8000-000000000017\">\r\n",
        "    <name>OwnedExtraForm</name>\r\n",
        "    <usePurposes>PersonalComputer</usePurposes>\r\n",
        "  </forms>\r\n",
        "</mdclass:ChartOfCharacteristicTypes>\r\n",
    );
    let project = minimal_edt_extension_project(
        "<chartsOfCharacteristicTypes>ChartOfCharacteristicTypes.AdoptedKinds</chartsOfCharacteristicTypes>",
        vec![
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/AdoptedKinds.mdo",
                cct_mdo.as_bytes().to_vec(),
            ),
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/Forms/ItemForm/Form.form",
                minimal_edt_form_xml(),
            ),
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/Forms/ItemForm/BaseForm/Form.form",
                minimal_edt_form_xml(),
            ),
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/Forms/OwnedExtraForm/Form.form",
                minimal_edt_form_xml(),
            ),
        ],
    );

    let converted = edt_to_xml(&project, &options_2_20()).expect("adopted CCT forms convert");
    let cct_xml = find_utf8(
        &converted.tree,
        "ChartsOfCharacteristicTypes/AdoptedKinds.xml",
    );
    assert!(cct_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(cct_xml.contains("<Form>ItemForm</Form>"));
    assert!(cct_xml.contains("<Form>OwnedExtraForm</Form>"));

    let adopted_form_xml = find_utf8(
        &converted.tree,
        "ChartsOfCharacteristicTypes/AdoptedKinds/Forms/ItemForm.xml",
    );
    assert!(adopted_form_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(
        adopted_form_xml.contains(
            "<ExtendedConfigurationObject>a5000000-0000-4000-8000-000000000016</ExtendedConfigurationObject>"
        )
    );
    assert!(adopted_form_xml.contains("<xr:Property>Form</xr:Property>"));

    let adopted_body = find_utf8(
        &converted.tree,
        "ChartsOfCharacteristicTypes/AdoptedKinds/Forms/ItemForm/Ext/Form.xml",
    );
    assert!(adopted_body.contains("<BaseForm"));

    let owned_form_xml = find_utf8(
        &converted.tree,
        "ChartsOfCharacteristicTypes/AdoptedKinds/Forms/OwnedExtraForm.xml",
    );
    assert!(!owned_form_xml.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));

    // Directory route must agree.
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt-cct");
    publish_new_with_limits(project.tree(), &installed, ReaderLimits::default()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options_2_20())
        .expect("directory adopted CCT forms convert");
    assert_eq!(
        std::fs::read_to_string(
            disk.stage_root()
                .join("ChartsOfCharacteristicTypes/AdoptedKinds/Forms/ItemForm.xml")
        )
        .unwrap(),
        adopted_form_xml
    );

    // Unsupported property on adopted CCT must still fail closed.
    let bad_cct = cct_mdo.replace(
        "<codeLength>9</codeLength>",
        "<codeLength>9</codeLength>\r\n  <unknownProperty>bad</unknownProperty>",
    );
    let bad_project = minimal_edt_extension_project(
        "<chartsOfCharacteristicTypes>ChartOfCharacteristicTypes.AdoptedKinds</chartsOfCharacteristicTypes>",
        vec![
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/AdoptedKinds.mdo",
                bad_cct.into_bytes(),
            ),
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/Forms/ItemForm/Form.form",
                minimal_edt_form_xml(),
            ),
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/Forms/ItemForm/BaseForm/Form.form",
                minimal_edt_form_xml(),
            ),
            (
                "src/ChartsOfCharacteristicTypes/AdoptedKinds/Forms/OwnedExtraForm/Form.form",
                minimal_edt_form_xml(),
            ),
        ],
    );
    assert!(edt_to_xml(&bad_project, &options_2_20()).is_err());
}

// ============================================================================
// #1306: Adopted nested form <extension><synonym>Extended</synonym>
// ============================================================================

#[test]
fn edt_adopted_form_extended_synonym_converts_and_rejects_invalid_controls() {
    let make_catalog = |form_controls: &str, form_synonyms: &str| {
        format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
                "<mdclass:Catalog xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
                "xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" ",
                "xmlns:mdclassExtension=\"http://g5.1c.ru/v8/dt/metadata/mdclass/extension\" ",
                "uuid=\"a6000000-0000-4000-8000-000000000001\">\r\n",
                "  <producedTypes>\r\n",
                "    <objectType typeId=\"a6000000-0000-4000-8000-000000000002\" valueTypeId=\"a6000000-0000-4000-8000-000000000003\"/>\r\n",
                "    <refType typeId=\"a6000000-0000-4000-8000-000000000004\" valueTypeId=\"a6000000-0000-4000-8000-000000000005\"/>\r\n",
                "    <selectionType typeId=\"a6000000-0000-4000-8000-000000000006\" valueTypeId=\"a6000000-0000-4000-8000-000000000007\"/>\r\n",
                "    <listType typeId=\"a6000000-0000-4000-8000-000000000008\" valueTypeId=\"a6000000-0000-4000-8000-000000000009\"/>\r\n",
                "    <managerType typeId=\"a6000000-0000-4000-8000-000000000010\" valueTypeId=\"a6000000-0000-4000-8000-000000000011\"/>\r\n",
                "  </producedTypes>\r\n",
                "  <name>AdoptedCatalog</name>\r\n",
                "  <objectBelonging>Adopted</objectBelonging>\r\n",
                "  <extension xsi:type=\"mdclassExtension:CatalogExtension\"/>\r\n",
                "  <forms uuid=\"a6000000-0000-4000-8000-000000000012\">\r\n",
                "    <name>ItemForm</name>\r\n",
                "{form_synonyms}",
                "    <objectBelonging>Adopted</objectBelonging>\r\n",
                "    <extension xsi:type=\"mdclassExtension:BasicFormExtension\">\r\n",
                "{form_controls}",
                "    </extension>\r\n",
                "  </forms>\r\n",
                "</mdclass:Catalog>\r\n",
            ),
            form_synonyms = form_synonyms,
            form_controls = form_controls,
        )
    };
    let good_synonyms = concat!(
        "    <synonym>\r\n",
        "      <key>ru</key>\r\n",
        "      <value>Форма элемента</value>\r\n",
        "    </synonym>\r\n",
        "    <synonym>\r\n",
        "      <key>en</key>\r\n",
        "      <value>Item Form</value>\r\n",
        "    </synonym>\r\n",
    );
    let good_controls = concat!(
        "      <synonym>Extended</synonym>\r\n",
        "      <form>Extended</form>\r\n",
    );
    let project = minimal_edt_extension_project(
        "<catalogs>Catalog.AdoptedCatalog</catalogs>",
        vec![
            (
                "src/Catalogs/AdoptedCatalog/AdoptedCatalog.mdo",
                make_catalog(good_controls, good_synonyms).into_bytes(),
            ),
            (
                "src/Catalogs/AdoptedCatalog/Forms/ItemForm/Form.form",
                minimal_edt_form_xml(),
            ),
        ],
    );

    let converted = edt_to_xml(&project, &options_2_20()).expect("extended form synonym convert");
    let form_desc = find_utf8(
        &converted.tree,
        "Catalogs/AdoptedCatalog/Forms/ItemForm.xml",
    );
    assert!(form_desc.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
    assert!(form_desc.contains("<v8:content>Форма элемента</v8:content>"));
    assert!(form_desc.contains("<v8:content>Item Form</v8:content>"));
    assert!(form_desc.contains("<FormType>Managed</FormType>"));
    assert!(form_desc.contains("<xr:Property>Form</xr:Property>"));
    assert!(
        !form_desc.contains("<xr:Property>Synonym</xr:Property>"),
        "Synonym is a property, not a PropertyState: {form_desc}"
    );

    // Rejections: non-Extended control, duplicate control, property without control, control without property.
    let bad_cases = [
        (
            "checked_synonym_control",
            "      <synonym>Checked</synonym>\r\n      <form>Extended</form>\r\n",
            good_synonyms,
        ),
        (
            "duplicate_synonym_control",
            "      <synonym>Extended</synonym>\r\n      <synonym>Extended</synonym>\r\n      <form>Extended</form>\r\n",
            good_synonyms,
        ),
        (
            "synonym_without_control",
            "      <form>Extended</form>\r\n",
            good_synonyms,
        ),
        ("control_without_synonym", good_controls, ""),
    ];
    for (label, controls, synonyms) in bad_cases {
        let bad_project = minimal_edt_extension_project(
            "<catalogs>Catalog.AdoptedCatalog</catalogs>",
            vec![
                (
                    "src/Catalogs/AdoptedCatalog/AdoptedCatalog.mdo",
                    make_catalog(controls, synonyms).into_bytes(),
                ),
                (
                    "src/Catalogs/AdoptedCatalog/Forms/ItemForm/Form.form",
                    minimal_edt_form_xml(),
                ),
            ],
        );
        assert!(
            edt_to_xml(&bad_project, &options_2_20()).is_err(),
            "{label} must fail closed"
        );
    }
}

// ============================================================================
// #1320: CheckBoxField <extInfo><font> symmetric EDT <-> Designer round-trip
// ============================================================================

#[test]
fn edt_checkbox_field_extinfo_font_roundtrips_symmetrically_and_rejects_invalid_kinds() {
    let edt_lf = include_bytes!("fixtures/v010-edt-fixes/checkbox-extinfo-font.form");
    let edt_crlf = std::str::from_utf8(edt_lf)
        .unwrap()
        .replace('\n', "\r\n")
        .into_bytes();

    // 1. Direct form codec round-trip: EDT -> IR -> Designer -> IR -> EDT.
    let form_from_edt = read_form(FormDialect::Edt, edt_lf).expect("read EDT CheckBoxField font");
    let designer_bytes = with_roundtrip_target(FormatVersion::new(2, 20), || {
        write_form(FormDialect::Designer, &form_from_edt)
    })
    .expect("write Designer CheckBoxField font");
    let designer_text = std::str::from_utf8(&designer_bytes).unwrap();
    let check_box_type_pos = designer_text
        .find("<CheckBoxType>Tumbler</CheckBoxType>")
        .expect("Designer CheckBoxType");
    let font_pos = designer_text
        .find("<Font ref=\"style:NormalTextFont\" kind=\"StyleItem\" scale=\"100\"/>")
        .expect("Designer CheckBoxField Font");
    let edit_format_pos = designer_text
        .find("<EditFormat>")
        .expect("Designer CheckBoxField EditFormat");
    let item_width_pos = designer_text
        .find("<ItemWidth>15</ItemWidth>")
        .expect("Designer CheckBoxField ItemWidth");
    assert!(
        check_box_type_pos < font_pos
            && font_pos < edit_format_pos
            && edit_format_pos < item_width_pos,
        "Designer CheckBoxField order must be CheckBoxType -> Font -> EditFormat -> ItemWidth:\n{designer_text}"
    );

    let form_from_designer = read_form(FormDialect::Designer, &designer_bytes)
        .expect("read Designer CheckBoxField font");
    let regenerated_edt =
        write_form(FormDialect::Edt, &form_from_designer).expect("write EDT CheckBoxField font");
    assert_eq!(
        String::from_utf8(regenerated_edt).unwrap(),
        String::from_utf8(edt_crlf).unwrap(),
        "Designer -> EDT round-trip must reproduce canonical CheckBoxField extInfo font"
    );

    // 2. Rejections: unknown child in CheckBoxFieldExtInfo, and <font> on non-font ProgressBarFieldExtInfo.
    let unknown_child = std::str::from_utf8(edt_lf).unwrap().replace(
        "<itemWidth>15</itemWidth>",
        "<itemWidth>15</itemWidth>\n      <mystery/>",
    );
    assert!(read_form(FormDialect::Edt, unknown_child.as_bytes()).is_err());

    let non_font_field = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<form:Form xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:core=\"http://g5.1c.ru/v8/dt/mcore\" xmlns:form=\"http://g5.1c.ru/v8/dt/form\">\r\n",
        "  <items xsi:type=\"form:FormField\">\r\n",
        "    <name>ProgressItem</name>\r\n",
        "    <id>1</id>\r\n",
        "    <visible>true</visible>\r\n",
        "    <enabled>true</enabled>\r\n",
        "    <userVisible><common>true</common></userVisible>\r\n",
        "    <extendedTooltip><name>ProgressItemExtendedTooltip</name><id>2</id><type>Label</type><autoMaxWidth>true</autoMaxWidth><autoMaxHeight>true</autoMaxHeight><extInfo xsi:type=\"form:LabelDecorationExtInfo\"><horizontalAlign>Left</horizontalAlign></extInfo></extendedTooltip>\r\n",
        "    <contextMenu><name>ProgressItemContextMenu</name><id>3</id><autoFill>true</autoFill></contextMenu>\r\n",
        "    <type>ProgressBarField</type>\r\n",
        "    <editMode>Enter</editMode>\r\n",
        "    <showInHeader>true</showInHeader>\r\n",
        "    <headerHorizontalAlign>Left</headerHorizontalAlign>\r\n",
        "    <showInFooter>true</showInFooter>\r\n",
        "    <extInfo xsi:type=\"form:ProgressBarFieldExtInfo\">\r\n",
        "      <font xsi:type=\"core:FontRef\"><font>Style.NormalTextFont</font></font>\r\n",
        "    </extInfo>\r\n",
        "  </items>\r\n",
        "  <autoCommandBar><name>FormCommandBar</name><id>-1</id><horizontalAlign>Left</horizontalAlign><autoFill>true</autoFill></autoCommandBar>\r\n",
        "  <autoTitle>true</autoTitle><autoUrl>true</autoUrl><group>Vertical</group><autoFillCheck>true</autoFillCheck><allowFormCustomize>true</allowFormCustomize><enabled>true</enabled><showTitle>true</showTitle><showCloseButton>true</showCloseButton>\r\n",
        "  <commandInterface><navigationPanel/><commandBar/></commandInterface>\r\n",
        "</form:Form>\r\n",
    );
    assert!(
        read_form(FormDialect::Edt, non_font_field.as_bytes()).is_err(),
        "non-font field extInfo <font> must remain rejected"
    );

    // 3. Full DataProcessor EDT -> XML -> EDT conversion (memory + directory).
    let processor_mdo = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<mdclass:DataProcessor xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"a7000000-0000-4000-8000-000000000001\">\r\n",
        "  <producedTypes>\r\n",
        "    <objectType typeId=\"a7000000-0000-4000-8000-000000000002\" valueTypeId=\"a7000000-0000-4000-8000-000000000003\"/>\r\n",
        "    <managerType typeId=\"a7000000-0000-4000-8000-000000000004\" valueTypeId=\"a7000000-0000-4000-8000-000000000005\"/>\r\n",
        "  </producedTypes>\r\n",
        "  <name>ToggleProcessor</name>\r\n",
        "  <useStandardCommands>true</useStandardCommands>\r\n",
        "  <forms uuid=\"a7000000-0000-4000-8000-000000000006\">\r\n",
        "    <name>MainForm</name>\r\n",
        "    <usePurposes>PersonalComputer</usePurposes>\r\n",
        "  </forms>\r\n",
        "</mdclass:DataProcessor>\r\n",
    );
    let project = minimal_edt_extension_project(
        "<dataProcessors>DataProcessor.ToggleProcessor</dataProcessors>",
        vec![
            (
                "src/DataProcessors/ToggleProcessor/ToggleProcessor.mdo",
                processor_mdo.as_bytes().to_vec(),
            ),
            (
                "src/DataProcessors/ToggleProcessor/Forms/MainForm/Form.form",
                edt_lf.to_vec(),
            ),
        ],
    );
    let xml = edt_to_xml(&project, &options_2_20()).expect("EDT -> XML CheckBoxField font");
    let form_xml = find_utf8(
        &xml.tree,
        "DataProcessors/ToggleProcessor/Forms/MainForm/Ext/Form.xml",
    );
    assert!(
        form_xml.contains("<Font ref=\"style:NormalTextFont\" kind=\"StyleItem\" scale=\"100\"/>")
    );
    assert!(form_xml.contains("<ItemWidth>15</ItemWidth>"));

    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("edt-checkbox");
    publish_new_with_limits(project.tree(), &installed, ReaderLimits::default()).unwrap();
    let disk = read_directory_source(&installed)
        .unwrap()
        .edt_to_xml(&options_2_20())
        .expect("directory EDT -> XML CheckBoxField font");
    assert_eq!(
        std::fs::read_to_string(
            disk.stage_root()
                .join("DataProcessors/ToggleProcessor/Forms/MainForm/Ext/Form.xml")
        )
        .unwrap(),
        form_xml
    );
}
